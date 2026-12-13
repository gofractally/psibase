//! The engine: what the plugin holds in memory while Chat is open, the
//! receive pipeline, the send pipeline, and the work it owes the chain.
//!
//! MEMORY IS THE TRUTH for what is small and needed at once (the pinned
//! keys, the conversations' heads, the groups, the state map, the outbox):
//! it is read whole from the sealed tables at `open` and every change is
//! written through. Messages, attachments and envelopes are only in their
//! tables and are read when asked for.
//!
//! ONE THING AT A TIME. Tasks interleave at every `await`, so everything
//! that changes the store runs under [`lock`]: a view's command and the
//! handling of one incoming envelope never mix. The lock is not held while
//! a transaction is signed, during a pause, or while another app's plugin
//! is asked. (It IS held while the account's vault is asked for a signature
//! or a slot's secret, `crate::keyring`: that is the device's own, and what
//! it answers belongs to the one thing being done.)

use crate::answers;
use crate::calls;
use crate::carrier::{self, Carried, Route};
use crate::direct;
use crate::files;
use crate::keyring::{self, Keyring};
use crate::rand;
use crate::store::{
    self, code, AttMeta, ChunkRow, ConvRow, DueRow, DueRows, HeldRow, Msg, OpRow, OutRow, PicRow,
    PinRow, Reacted, StateRow, CHUNK,
};
use chat_client_api::{self as api, events};
use chat_core::clear;
use chat_core::group::{self, Applied, Group, GroupError};
use chat_core::keys::{valid_key, APP};
use chat_core::order;
use chat_core::receive::{self, Lookup, Membership, Received, Reject};
use chat_core::schema::{self, Carrier, ChatWire, Messages};
use chat_core::seal::{self, Kind, MySlot, OpenError};
use chat_core::state::{self, StateMap};
use chat_core::wire::{
    self, Account, Body, GroupOps, GroupPicture, Message, PictureRef, Sealed, SignedOp, What,
};
use chat_core::{conv, Id, PinnedKey};
use chat_wire::limits::{MAX_ACK, MAX_BODY};
use key_roots_client_api as roots;
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, host, kind, Error, Notify, Remote, Result};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// Envelopes kept for a group this device does not know yet, at most.
pub const MAX_HELD: usize = 64;
/// How long work waits for more of its kind before `sync` makes a transaction of it.
pub const DEBOUNCE_MS: u64 = 1_000;
/// AN ACKNOWLEDGEMENT IS NOT PUSHED IN THE MOMENT ITS MAIL ARRIVED. A node tells of a mail (the live event)
/// a moment before a transaction pushed to it is tried on a state that has the mail: an `ack` pushed within
/// that moment is refused, "no such mail", and everything in its transaction with it (measured on a node of
/// one-second blocks: pushed 140 ms after the event, refused). So acknowledgements younger than this are
/// left out of a transaction; `sync` and `mark_read`, which nobody waits for, wait until they are not.
pub const ACK_SETTLE_MS: u64 = 1_000;
/// How often in a row a view is asked to `sync` again after the chain refused an acknowledgement of mails that are still there.
const ACK_TRIES: u8 = 3;
/// The most `send` actions of one transaction, and the most bytes of their bodies.
const MAX_SENDS: usize = 16;
const MAX_TX_BYTES: usize = 96 * 1024;
/// The most pages of an inbox one catch-up reads (50 mails each).
const MAX_INBOX_PAGES: usize = 400;
/// The characters of a line's preview.
const PREVIEW: usize = 120;

// ------------------------------------------------------------------ memory

#[derive(Default)]
pub struct Core {
    pub user: String,
    pub me: Account,
    /// Chat is open for the user on this device: its own keys in Chat (public) and the store key.
    pub keyring: Option<Rc<Keyring>>,
    /// What stands between the account and its keys in Chat here, in the words of `api::keys`; "": `open` was not asked yet.
    pub keys: &'static str,
    /// Raised at every `open` and `close`: a task of an earlier one stops.
    pub epoch: u64,
    pub device: Id,
    /// Every key row ever pinned, by account, ascending by version.
    pub pins: BTreeMap<Account, Vec<PinnedKey>>,
    pub groups: BTreeMap<Id, Group>,
    /// The groups' pictures whose bytes are in the table `Pic`: (group, SHA-256).
    pub pictures: BTreeSet<(Id, [u8; 32])>,
    pub convs: BTreeMap<Id, ConvRow>,
    pub state: Option<StateMap>,
    pub held: VecDeque<HeldRow>,
    pub outbox: BTreeMap<Id, OutRow>,
    /// Outbox rows a transaction in flight carries.
    flying: BTreeSet<Id>,
    /// Mails to acknowledge.
    pub acks: Vec<u64>,
    /// When the newest of them was noted (ms): see [`ACK_SETTLE_MS`].
    acks_at: u64,
    pub due: Vec<DueRow>,
    /// When the oldest pending work was noted (ms); 0: none is pending.
    pending_since: u64,
    syncing: bool,
    /// The time the last message made here said: the next says a later one (`send_time`).
    sent_last: u64,
    /// Operations of the user's own that lost a fork and were issued again.
    reissued: BTreeSet<[u8; 32]>,
    /// The subscription to the service's events was started.
    pub started: bool,
    /// What Profiles said of an account, and when.
    pub names: BTreeMap<String, (String, String, u64)>,
    pub profiles_refused_at: u64,
    /// How often in a row the chain refused an acknowledgement of mails that are all still in the inbox,
    /// and that this happened in the flush that is running (it stops: the same work is not taken again at once).
    ack_tries: u8,
    stalled: bool,
    /// Transactions this instance made that were applied.
    pub transactions: u32,
    /// The accounts that knocked since this plugin started ("X wants to
    /// write to you"): kept in memory only, so that an account with no
    /// key roots, which has no store here yet, is told too.
    pub knocks: BTreeSet<Account>,
    /// The knocks made and not yet said to be sent: what each signed.
    knocking: BTreeMap<Account, wire::KnockSigned>,
    /// THE CHAIN-SIGNAL FALLBACK of the introducer: introductions that
    /// wait for a transaction (`chat::signal`), each for one account, as
    /// one or more events' data.
    pub signals: Vec<(Account, Vec<Vec<u8>>)>,
    /// The person's settings (the default until Chat is open here).
    pub settings: api::Settings,
    /// When they were last set, on whichever device (the newer of this device's and Files' holds).
    pub settings_at: u64,
    /// Why the settings are not in the account's Files; empty: they are, or nothing was ever set.
    pub settings_note: String,
}

thread_local! {
    static CORE: RefCell<Core> = RefCell::new(Core::default());
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static WAITING: RefCell<VecDeque<Waker>> = const { RefCell::new(VecDeque::new()) };
}

pub fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    CORE.with(|core| f(&mut core.borrow_mut()))
}

impl Core {
    /// The version of the user's own key roots that Chat is open with; 0: it is not open.
    pub fn my_version(&self) -> u32 {
        self.keyring
            .as_ref()
            .map_or(0, |keyring| keyring.me.version)
    }
    pub fn pin(&self, account: Account) -> Option<PinnedKey> {
        self.pins.get(&account).and_then(|all| all.last().copied())
    }
    pub fn pin_at(&self, account: Account, version: u32) -> Option<PinnedKey> {
        self.pins
            .get(&account)
            .and_then(|all| all.iter().find(|pin| pin.version == version).copied())
    }
    pub fn pending(&self) -> u32 {
        (self.acks.len()
            + self.due.len()
            + self.signals.len()
            + self
                .outbox
                .values()
                .filter(|out| out.state == code::SENDING)
                .count()) as u32
    }
    /// Whether a first message from `peer` is shown as a conversation and
    /// not as a request: the user opened or accepted the conversation of
    /// the two, or is in a group with it that is not itself a request.
    pub fn known(&self, peer: Account) -> bool {
        let dm = conv::dm(self.me, peer);
        if self.convs.get(&dm).is_some_and(|row| !row.request)
            || self.flag(&state_key("accept", &dm))
        {
            return true;
        }
        self.convs.values().any(|row| {
            row.group
                && !row.request
                && !row.left
                && self
                    .groups
                    .get(&row.id)
                    .is_some_and(|group| group.is_member(peer))
        })
    }
    /// A group's picture as its log names it, where its bytes are on this
    /// device. None: it has none, or the bytes never came (or were not
    /// what the log names): a view draws the generated one.
    pub fn picture(&self, conv: &Id) -> Option<PictureRef> {
        self.groups
            .get(conv)
            .and_then(|group| group.picture())
            .filter(|picture| self.pictures.contains(&(*conv, picture.hash)))
            .cloned()
    }
    pub fn flag(&self, key: &str) -> bool {
        self.state
            .as_ref()
            .is_some_and(|state| state.get(key).is_some())
    }
    fn note_pending(&mut self) {
        if self.pending_since == 0 {
            self.pending_since = pcp::now_ms().max(1);
        }
    }
}

/// The key of a state entry about a conversation.
pub fn state_key(what: &str, conv: &Id) -> String {
    format!("{what}/{}", hex(conv))
}

pub fn hex(bytes: &[u8]) -> String {
    psio::hex::to_hex_lower(bytes)
}

pub fn id_of(text: &str) -> Result<Id> {
    psio::hex::from_hex(text)
        .ok()
        .and_then(|bytes| <Id>::try_from(bytes).ok())
        .ok_or_else(|| Error::new("an id is 32 hex digits"))
}

pub fn name(account: Account) -> String {
    AccountNumber::new(account).to_string()
}

pub fn account(name: &str) -> Result<Account> {
    AccountNumber::from_exact(name)
        .map(|account| account.value)
        .map_err(|_| Error::new(format!("{name} is not an account")))
}

pub fn keyring() -> Result<Rc<Keyring>> {
    with(|core| core.keyring.clone()).ok_or_else(|| {
        Error::new("Chat is not open on this device (what stands in the way is `status().keys`)")
    })
}

pub(crate) fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

pub fn changed(conv: &Id) {
    emit().changed(hex(conv));
}

pub fn status_changed() {
    emit().status();
}

pub(crate) fn want_sync() {
    with(|core| core.note_pending());
    emit().sync_wanted();
}

pub fn preview(text: &str) -> String {
    text.chars().take(PREVIEW).collect()
}

// -------------------------------------------------------------------- lock

/// Held by the one task that changes the store.
pub struct Guard(());

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = BUSY.try_with(|busy| busy.set(false));
        if let Ok(Some(waker)) = WAITING.try_with(|waiting| waiting.borrow_mut().pop_front()) {
            waker.wake();
        }
    }
}

struct Acquire;

impl Future for Acquire {
    type Output = Guard;
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Guard> {
        if BUSY.with(|busy| busy.replace(true)) {
            WAITING.with(|waiting| waiting.borrow_mut().push_back(context.waker().clone()));
            Poll::Pending
        } else {
            Poll::Ready(Guard(()))
        }
    }
}

pub async fn lock() -> Guard {
    Acquire.await
}

// ------------------------------------------------------------------- chain

async fn ask(text: String) -> Result<Vec<u8>> {
    host::query(text).await.map(String::into_bytes)
}

/// The network's id: what every key in Chat is bound to.
pub fn chain() -> Result<[u8; 32]> {
    roots::chain_id(&host::chain()).ok_or_else(|| Error::new("the network's id is not one"))
}

/// What the directory of key roots says of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// There is such an account.
    pub exists: bool,
    /// Its keys in Chat, made from the roots it published. None: it has
    /// published none (it never signed in since accounts have roots), and
    /// NOTHING CAN BE SEALED TO IT.
    pub keys: Option<PinnedKey>,
}

/// What the directory (`key-roots`) says of these accounts, in the order
/// asked: whether each is an account, and its keys IN CHAT, which anybody
/// derives from the two roots it published. Asks nobody anything.
pub async fn chain_accounts(accounts: &[Account]) -> Result<Vec<Known>> {
    let mut rows = Vec::with_capacity(accounts.len());
    if accounts.is_empty() {
        return Ok(rows);
    }
    let chain = chain()?;
    for some in accounts.chunks(roots::MAX_ACCOUNTS) {
        let names: Vec<String> = some.iter().map(|account| name(*account)).collect();
        let entries = roots::api::Proxy(Remote::new(roots::SERVICE))
            .roots_of(names)
            .await?;
        if entries.len() != some.len() {
            return Err(Error::new(
                "the key roots directory's answer: not the accounts that were asked for",
            ));
        }
        for (account, entry) in some.iter().zip(&entries) {
            rows.push(match entry.keys(APP, &chain) {
                Ok(keys) => Known {
                    exists: true,
                    keys: Some(PinnedKey {
                        account: *account,
                        version: keys.version,
                        enc: keys.enc,
                        sign: keys.sig,
                        chain,
                    }),
                },
                Err(roots::NoKeys::NoAccount) => Known {
                    exists: false,
                    keys: None,
                },
                Err(_) => Known {
                    exists: true,
                    keys: None,
                },
            });
        }
    }
    Ok(rows)
}

/// The keys in Chat of these accounts as the chain has their roots now, in the order asked.
pub async fn chain_keys(accounts: &[Account]) -> Result<Vec<Option<PinnedKey>>> {
    Ok(chain_accounts(accounts)
        .await?
        .into_iter()
        .map(|known| known.keys)
        .collect())
}

// -------------------------------------------------------------------- pins

/// What became of an account's keys that were offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinned {
    /// Pinned: the account's first.
    First,
    /// What is pinned already.
    Same,
    /// Of a later version of its roots: pinned, and its conversations say so.
    Raised,
    /// Of a lower version than the pinned one, other keys for a pinned
    /// version, or no keys at all: not taken.
    Refused,
}

/// Takes an account's keys in Chat as the directory of key roots has them
/// (`chain_keys`): pins them on first use, follows a later version of the
/// account's roots (its conversations are then `safety_changed`), and
/// REFUSES a lower one. Under the lock.
pub(crate) async fn take_row(
    keyring: &Keyring,
    account: Account,
    row: &PinnedKey,
) -> Result<Pinned> {
    if row.account != account
        || row.version == 0
        || row.chain != keyring.me.chain
        || !valid_key(&row.enc)
        || !valid_key(&row.sign)
    {
        return Ok(Pinned::Refused);
    }
    let (pin, version) = (*row, row.version);
    let outcome = with(|core| {
        let all = core.pins.entry(account).or_default();
        if let Some(held) = all.iter().find(|held| held.version == version) {
            return if *held == pin {
                Pinned::Same
            } else {
                Pinned::Refused
            };
        }
        match all.last() {
            None => {
                all.push(pin);
                Pinned::First
            }
            Some(newest) if version > newest.version => {
                all.push(pin);
                Pinned::Raised
            }
            Some(_) => Pinned::Refused,
        }
    });
    match outcome {
        Pinned::First | Pinned::Raised => {
            let row = PinRow { account, version, enc: pin.enc, sign: pin.sign };
            store::put::<store::Pin>(keyring, &store::key_pin(account, version), &store::pack(&row)).await?;
            if outcome == Pinned::Raised && account != with(|core| core.me) {
                safety_changed(keyring, account).await?;
            }
        }
        Pinned::Refused => pcp::log(&format!("chat: the keys of {} at version {version} of its roots were refused (a lower version, or other keys for a pinned one)", name(account))),
        Pinned::Same => {}
    }
    Ok(outcome)
}

/// Every conversation with `account` says its safety info changed, until
/// the user acknowledges it.
async fn safety_changed(keyring: &Keyring, account: Account) -> Result<()> {
    let convs: Vec<Id> = with(|core| {
        core.convs
            .values()
            .filter(|row| {
                if row.group {
                    core.groups
                        .get(&row.id)
                        .is_some_and(|group| group.is_member(account))
                } else {
                    row.peer == account
                }
            })
            .map(|row| row.id)
            .collect()
    });
    for id in convs {
        with(|core| core.convs.get_mut(&id).map(|row| row.safety = true));
        let line = Msg {
            id: rand::bytes::<16>()?,
            from: account,
            sent_ms: pcp::now_ms(),
            kind: code::SAFETY,
            text: name(account),
            state: code::SENT,
            ..Msg::default()
        };
        append(keyring, &id, line, &[], false).await?;
        changed(&id);
    }
    Ok(())
}

/// Pins the keys of accounts that have none pinned, from the chain.
/// Answers those that still have none: accounts that have published no key
/// roots (yet).
pub async fn pin_missing(keyring: &Keyring, accounts: &[Account]) -> Result<Vec<Account>> {
    let mut missing: Vec<Account> = with(|core| {
        accounts
            .iter()
            .copied()
            .filter(|account| core.pin(*account).is_none())
            .collect()
    });
    missing.sort_unstable();
    missing.dedup();
    if missing.is_empty() {
        return Ok(missing);
    }
    let rows = chain_keys(&missing).await?;
    for (account, row) in missing.iter().zip(&rows) {
        if let Some(row) = row {
            take_row(keyring, *account, row).await?;
        }
    }
    Ok(with(|core| {
        missing
            .into_iter()
            .filter(|account| core.pin(*account).is_none())
            .collect()
    }))
}

/// For a group's members: every one must have published its key roots.
/// (A message to one account that has none is HELD, [`send_body`]; a
/// group's log and what is said in it are not: a member who can open
/// nothing would be counted as one, so it is added after it has signed in.)
pub async fn ensure_pins(keyring: &Keyring, accounts: &[Account]) -> Result<()> {
    match pin_missing(keyring, accounts).await?.first() {
        Some(account) => Err(Error::new(format!(
            "{} has not signed in yet: an account can be added to a group after it has",
            name(*account)
        ))),
        None => Ok(()),
    }
}

/// For `open_dm`: `account` must be an account of the network. Its keys
/// are pinned now if it has any; it need not have. Under the lock.
pub async fn must_exist(keyring: &Keyring, account: Account) -> Result<()> {
    if with(|core| core.pin(account).is_some()) {
        return Ok(());
    }
    let known = chain_accounts(&[account]).await?.remove(0);
    if !known.exists {
        return Err(Error::new(format!(
            "there is no account named {}",
            name(account)
        )));
    }
    if let Some(row) = known.keys {
        take_row(keyring, account, &row).await?;
    }
    Ok(())
}

// ----------------------------------------------------------- conversations

pub async fn save_conv(keyring: &Keyring, id: &Id) -> Result<()> {
    match with(|core| core.convs.get(id).cloned()) {
        Some(row) => store::put::<store::Conv>(keyring, id, &store::pack(&row)).await,
        None => store::erase::<store::Conv>(keyring, id).await,
    }
}

pub async fn read_chunk(keyring: &Keyring, conv: &Id, n: u32) -> Result<ChunkRow> {
    match store::get::<store::Chunk>(keyring, &store::key_chunk(conv, n)).await? {
        Some(plain) => store::unpack(&plain),
        None => Ok(ChunkRow::default()),
    }
}

async fn write_chunk(keyring: &Keyring, conv: &Id, n: u32, chunk: &ChunkRow) -> Result<()> {
    store::put::<store::Chunk>(keyring, &store::key_chunk(conv, n), &store::pack(chunk)).await
}

/// A message's number in its conversation.
pub async fn loc(keyring: &Keyring, conv: &Id, id: &Id) -> Result<Option<u32>> {
    Ok(store::get::<store::Loc>(keyring, &store::key_loc(conv, id))
        .await?
        .and_then(|plain| plain.try_into().ok())
        .map(u32::from_le_bytes))
}

pub async fn find(keyring: &Keyring, conv: &Id, id: &Id) -> Result<Option<Msg>> {
    let Some(seq) = loc(keyring, conv, id).await? else {
        return Ok(None);
    };
    Ok(read_chunk(keyring, conv, seq / CHUNK)
        .await?
        .messages
        .into_iter()
        .nth((seq % CHUNK) as usize)
        .filter(|msg| msg.id == *id))
}

/// Changes a stored message. False: it is not here, or `change` left it as it was.
pub async fn update(
    keyring: &Keyring,
    conv: &Id,
    id: &Id,
    change: impl FnOnce(&mut Msg) -> bool,
) -> Result<bool> {
    let Some(seq) = loc(keyring, conv, id).await? else {
        return Ok(false);
    };
    let mut chunk = read_chunk(keyring, conv, seq / CHUNK).await?;
    let Some(msg) = chunk
        .messages
        .get_mut((seq % CHUNK) as usize)
        .filter(|msg| msg.id == *id)
    else {
        return Ok(false);
    };
    if !change(msg) {
        return Ok(false);
    }
    write_chunk(keyring, conv, seq / CHUNK, &chunk).await?;
    Ok(true)
}

/// WHERE A LINE BELONGS in its conversation (`chat_core::order`): its
/// sender's time, or the moment this account first received it where that
/// was earlier (`at/`), then its id. The same on every device of the account.
fn place_of(core: &Core, conv: &Id, msg: &Msg) -> order::Place {
    order::place(
        msg.sent_ms,
        core.state
            .as_ref()
            .and_then(|state| state.time(&at_key(conv, &msg.id))),
        &msg.id,
    )
}

/// The line with this number in its conversation.
async fn line_at(keyring: &Keyring, conv: &Id, seq: u32) -> Result<Option<Msg>> {
    Ok(read_chunk(keyring, conv, seq / CHUNK)
        .await?
        .messages
        .into_iter()
        .nth((seq % CHUNK) as usize))
}

/// THE TIME A MESSAGE MADE NOW SAYS: now; at least a millisecond after
/// the one made here before it, so that two messages sent in one
/// millisecond stand everywhere in the order they were sent (their ids
/// would decide otherwise); and at least a millisecond after the time
/// every one of the newest lines here SAYS, so that an answer stands after
/// what it answers on its sender's device too, whose clock may be ahead of
/// this one. Where that raises it above now, now is written down as its
/// moment like any line's that says a later time (`arrived`).
async fn send_time(keyring: &Keyring, conv: &Id) -> Result<u64> {
    let count = with(|core| core.convs.get(conv).map_or(0, |row| row.count));
    let newest = if count == 0 {
        0
    } else {
        read_chunk(keyring, conv, (count - 1) / CHUNK)
            .await?
            .messages
            .iter()
            .map(|msg| msg.sent_ms)
            .max()
            .unwrap_or(0)
    };
    Ok(with(|core| {
        core.sent_last = pcp::now_ms().max(core.sent_last + 1);
        core.sent_last.max(newest.saturating_add(1))
    }))
}

/// The time a line is shown with and stands at: what it says, or the
/// moment it arrived where that was earlier.
pub fn time_of(conv: &Id, msg: &Msg) -> u64 {
    with(|core| place_of(core, conv, msg).0)
}

/// PUTS A LINE INTO A CONVERSATION THAT EXISTS, AT ITS PLACE: after the
/// last line that does not come after it (`place_of`), which for a line
/// that is newer than everything here is the end, found with one look. A
/// line that arrives late (from the mailbox after direct ones, or from
/// another device of the account) goes in among what is here, and the
/// lines after it move up by one. `unread`: it counts as one.
async fn append(
    keyring: &Keyring,
    conv: &Id,
    msg: Msg,
    attachments: &[Vec<u8>],
    unread: bool,
) -> Result<()> {
    let count = with(|core| core.convs.get(conv).map(|row| row.count))
        .ok_or_else(|| Error::new("no such conversation"))?;
    let new = with(|core| place_of(core, conv, &msg));
    // From the end backwards: the lines that come after it (newest first), and what is before it in its chunk.
    let mut after: Vec<Msg> = Vec::new();
    let mut before: Vec<Msg> = Vec::new();
    let mut n = count.div_ceil(CHUNK);
    'find: while n > 0 {
        n -= 1;
        let mut messages = read_chunk(keyring, conv, n).await?.messages;
        while let Some(held) = messages.pop() {
            if with(|core| place_of(core, conv, &held)) <= new {
                messages.push(held);
                before = messages;
                break 'find;
            }
            after.push(held);
        }
    }
    after.reverse();
    let seq = count - after.len() as u32;
    if seq % CHUNK == 0 {
        // (It begins a chunk: what is before it is a whole chunk, which stays as it is.)
        before.clear();
    }
    for (index, bytes) in attachments.iter().enumerate() {
        store::put::<store::Attach>(
            keyring,
            &store::key_attach(conv, &msg.id, index as u32),
            bytes,
        )
        .await?;
    }
    store::put::<store::Loc>(keyring, &store::key_loc(conv, &msg.id), &seq.to_le_bytes()).await?;
    for (moved, held) in after.iter().enumerate() {
        store::put::<store::Loc>(
            keyring,
            &store::key_loc(conv, &held.id),
            &(seq + 1 + moved as u32).to_le_bytes(),
        )
        .await?;
    }
    // (The last line the list shows is the last text or missed call: this one, unless one comes after it.)
    let last = !after
        .iter()
        .any(|held| !held.deleted && (held.kind == code::TEXT || held.kind == code::CALL));
    with(|core| {
        if let Some(row) = core.convs.get_mut(conv) {
            row.count = count + 1;
            // (Its place's time: a clock that runs ahead does not move the conversation into the future.)
            row.last_at_ms = row.last_at_ms.max(new.0);
            match msg.kind {
                code::TEXT if last => {
                    row.last_text = if msg.text.is_empty() && !msg.attachments.is_empty() {
                        "Attachment".to_string()
                    } else {
                        preview(&msg.text)
                    };
                    row.last_from = msg.from;
                }
                code::CALL if last => {
                    row.last_text = call_said(&msg.note).to_string();
                    row.last_from = msg.from;
                }
                _ => {}
            }
            if unread {
                row.unread += 1;
            }
            // (The mark "everything below this number was read" keeps saying that of the lines it said it of.)
            if seq < row.read {
                row.read = if unread { seq } else { row.read + 1 };
            }
        }
    });
    let mut all = before;
    all.push(msg);
    all.extend(after);
    for (index, part) in all.chunks(CHUNK as usize).enumerate() {
        write_chunk(
            keyring,
            conv,
            seq / CHUNK + index as u32,
            &ChunkRow {
                messages: part.to_vec(),
            },
        )
        .await?;
    }
    save_conv(keyring, conv).await
}

/// Takes a line out of its conversation (the lines after it move down by
/// one); what is kept by its id (attachments, its envelope) stays. The line.
async fn take_out(keyring: &Keyring, conv: &Id, id: &Id) -> Result<Option<Msg>> {
    let (Some(seq), Some(count)) = (
        loc(keyring, conv, id).await?,
        with(|core| core.convs.get(conv).map(|row| row.count)),
    ) else {
        return Ok(None);
    };
    let first = seq / CHUNK;
    let mut all: Vec<Msg> = Vec::new();
    for n in first..count.div_ceil(CHUNK) {
        all.extend(read_chunk(keyring, conv, n).await?.messages);
    }
    let at = (seq % CHUNK) as usize;
    if all.get(at).map(|msg| msg.id) != Some(*id) {
        return Ok(None);
    }
    let msg = all.remove(at);
    for (index, part) in all.chunks(CHUNK as usize).enumerate() {
        write_chunk(
            keyring,
            conv,
            first + index as u32,
            &ChunkRow {
                messages: part.to_vec(),
            },
        )
        .await?;
    }
    if (count - 1) % CHUNK == 0 {
        store::erase::<store::Chunk>(keyring, &store::key_chunk(conv, (count - 1) / CHUNK)).await?;
    }
    for (index, held) in all.iter().enumerate().skip(at) {
        store::put::<store::Loc>(
            keyring,
            &store::key_loc(conv, &held.id),
            &(first * CHUNK + index as u32).to_le_bytes(),
        )
        .await?;
    }
    store::erase::<store::Loc>(keyring, &store::key_loc(conv, id)).await?;
    with(|core| {
        if let Some(row) = core.convs.get_mut(conv) {
            row.count = count - 1;
            if seq < row.read {
                row.read -= 1;
            }
        }
    });
    save_conv(keyring, conv).await?;
    Ok(Some(msg))
}

/// A line's place changed (another device of the account received it
/// earlier: `at/`): if it no longer stands between its neighbours, it is
/// taken out and put in again where it belongs. Whether it moved.
async fn put_again(keyring: &Keyring, conv: &Id, id: &Id) -> Result<bool> {
    let (Some(seq), Some(count)) = (
        loc(keyring, conv, id).await?,
        with(|core| core.convs.get(conv).map(|row| row.count)),
    ) else {
        return Ok(false);
    };
    let Some(msg) = line_at(keyring, conv, seq)
        .await?
        .filter(|msg| msg.id == *id)
    else {
        return Ok(false);
    };
    let here = with(|core| place_of(core, conv, &msg));
    let below = if seq > 0 {
        line_at(keyring, conv, seq - 1).await?
    } else {
        None
    };
    let above = if seq + 1 < count {
        line_at(keyring, conv, seq + 1).await?
    } else {
        None
    };
    let stands = with(|core| {
        below.is_none_or(|held| place_of(core, conv, &held) <= here)
            && above.is_none_or(|held| here <= place_of(core, conv, &held))
    });
    if stands {
        return Ok(false);
    }
    let Some(msg) = take_out(keyring, conv, id).await? else {
        return Ok(false);
    };
    append(keyring, conv, msg, &[], false).await?;
    Ok(true)
}

/// A LINE ARRIVES AT THE ACCOUNT NOW (somebody's, or one made here): if it
/// says a later time than now, now is written down as its time, once for
/// every device of the account (`chat_core::order`: nobody's clock puts a
/// line in the future).
async fn arrived(keyring: &Keyring, conv: &Id, id: &Id, sent_ms: u64) -> Result<()> {
    if let Some(now) = order::clamp(sent_ms, pcp::now_ms()) {
        // (Never a moment before the newest line here stands at: this device's clock may have been set back.)
        let moment = now.max(with(|core| {
            core.convs.get(conv).map_or(0, |row| row.last_at_ms)
        }));
        set_state(keyring, &at_key(conv, id), Some(&moment.to_le_bytes())).await?;
    }
    Ok(())
}

/// The conversation of the user and `peer`, made if there is none. Whether it is a request.
pub async fn ensure_dm(keyring: &Keyring, peer: Account, by_me: bool) -> Result<bool> {
    let (id, request, made) = with(|core| {
        let id = conv::dm(core.me, peer);
        if let Some(row) = core.convs.get(&id) {
            return (id, row.request, false);
        }
        let request = !by_me && !core.known(peer);
        core.convs.insert(
            id,
            ConvRow {
                id,
                peer,
                title: name(peer),
                request,
                ..ConvRow::default()
            },
        );
        (id, request, true)
    });
    if made {
        save_conv(keyring, &id).await?;
    }
    Ok(request)
}

// ------------------------------------------------------------------- state

/// Sets (or, with none, deletes) an entry of the state map and keeps it.
/// WHETHER THE MAP CHANGED: false where what was held holds (an earlier
/// time of a key whose earliest holds, a later saying of a reaction), and
/// then nothing is written and nothing is sent.
pub async fn set_state(keyring: &Keyring, key: &str, value: Option<&[u8]>) -> Result<bool> {
    let (before, entry) = with(|core| {
        let state = core.state.as_mut()?;
        let before = state.entry_of(key).cloned();
        let entry = match value {
            Some(value) => state.set(key, value),
            None => state.delete(key),
        }?;
        Some((before, entry))
    })
    .ok_or_else(|| Error::new("that does not fit the state kept on this device"))?;
    if before.as_ref() == Some(&entry) {
        return Ok(false);
    }
    // (This device's other open devices are told at once.)
    direct::push_state(std::slice::from_ref(&entry));
    store::put::<store::State>(keyring, key.as_bytes(), &store::pack(&StateRow { entry })).await?;
    Ok(true)
}

// ------------------------------------------------------- a call's line

/// Whether a line of somebody else's counts as unread: a text, and a call that was missed.
pub fn counts_unread(msg: &Msg) -> bool {
    msg.kind == code::TEXT || (msg.kind == code::CALL && msg.note == api::call_note::MISSED)
}

fn call_word(outcome: u8) -> &'static str {
    use wire::call_outcome::*;
    match outcome {
        MISSED => api::call_note::MISSED,
        NO_ANSWER => api::call_note::NO_ANSWER,
        CANCELLED => api::call_note::CANCELLED,
        BUSY => api::call_note::BUSY,
        DECLINED => api::call_note::DECLINED,
        _ => api::call_note::ANSWERED,
    }
}

/// What the list of conversations says of a call's line.
fn call_said(note: &str) -> &'static str {
    match note {
        api::call_note::MISSED => "Missed call",
        api::call_note::NO_ANSWER => "No answer",
        api::call_note::CANCELLED => "Cancelled call",
        api::call_note::BUSY => "Busy",
        api::call_note::DECLINED => "Declined call",
        _ => "Call",
    }
}

pub fn call_key(conv: &Id, call: &Id) -> String {
    format!("{}{}/{}", state::CALL, hex(conv), hex(call))
}

/// WHAT BECAME OF A CALL, as this device knows it: written as STATE
/// (`call/<conv>/<call>` = `wire::CallLog`), the one path the account's
/// devices already reconcile by, and the call's line is drawn from the
/// entry (here, and on each device the entry reaches: `merge_state`). Of
/// two words about one call the greater holds (`chat_core::state`): where
/// this device holds a greater one already, nothing is written. Under the lock.
pub async fn call_log(keyring: &Keyring, conv: &Id, call: &Id, log: wire::CallLog) -> Result<()> {
    let key = call_key(conv, call);
    let rank = |log: &wire::CallLog| (log.outcome, log.secs);
    let held = with(|core| {
        core.state
            .as_ref()
            .and_then(|state| state.entry_of(&key))
            .and_then(state::call_log)
    });
    if held.as_ref().is_some_and(|held| rank(held) >= rank(&log)) {
        return Ok(());
    }
    let value = wire::pack(&log).map_err(|_| Error::new("a call's outcome was not packed"))?;
    set_state(keyring, &key, Some(&value)).await?;
    call_line(keyring, conv, call).await?;
    changed(conv);
    Ok(())
}

/// The line of a call, from its state entry: put in at the time it rang,
/// or, where it stands already, made to say what the entry says now.
async fn call_line(keyring: &Keyring, conv: &Id, call: &Id) -> Result<()> {
    let Some(log) = with(|core| {
        core.state
            .as_ref()
            .and_then(|state| state.entry_of(&call_key(conv, call)))
            .and_then(state::call_log)
    }) else {
        return Ok(());
    };
    let me = with(|core| core.me);
    if !with(|core| core.convs.contains_key(conv)) {
        // (A conversation of two that is not on this device yet: it is made, as the account's own.)
        if log.peer == 0 || log.peer == me || conv::dm(me, log.peer) != *conv {
            return Ok(());
        }
        ensure_dm(keyring, log.peer, true).await?;
    }
    let (note, text) = (
        call_word(log.outcome).to_string(),
        format!("{} {}", if log.video { "video" } else { "voice" }, log.secs),
    );
    if loc(keyring, conv, call).await?.is_some() {
        let (n, t) = (note.clone(), text.clone());
        update(keyring, conv, call, move |msg| {
            let moved = msg.note != n || msg.text != t;
            msg.note = n;
            msg.text = t;
            moved
        })
        .await?;
        let last = with(|core| core.convs.get(conv).map(|row| row.count)).unwrap_or(0);
        if last > 0
            && line_at(keyring, conv, last - 1)
                .await?
                .is_some_and(|msg| msg.id == *call)
        {
            with(|core| {
                core.convs
                    .get_mut(conv)
                    .map(|row| row.last_text = call_said(&note).to_string())
            });
            save_conv(keyring, conv).await?;
        }
        return Ok(());
    }
    let line = Msg {
        id: *call,
        from: log.from,
        sent_ms: log.at_ms,
        kind: code::CALL,
        state: code::SENT,
        note,
        text,
        ..Msg::default()
    };
    let unread =
        counts_unread(&line) && line.from != me && !with(|core| core.flag(&seen_key(conv, call)));
    append(keyring, conv, line, &[], unread).await
}

/// The key of the state entry that says when a message was first read, on
/// any of the account's devices: `seen/<conv>/<message>`, the time as 8
/// bytes. THE EARLIEST HOLDS (`chat_core::state`).
pub fn seen_key(conv: &Id, id: &Id) -> String {
    format!("{}{}/{}", chat_core::state::SEEN, hex(conv), hex(id))
}

/// The key of the state entry that says when a message whose sender's
/// clock ran ahead first arrived at this account: `at/<conv>/<message>`,
/// a time. THE EARLIEST HOLDS, and it is the message's place in its
/// conversation on every device (`chat_core::order`).
pub fn at_key(conv: &Id, id: &Id) -> String {
    format!("{}{}/{}", state::AT, hex(conv), hex(id))
}

/// The keys of the TICKS under a message of the user's own: when `account`
/// first had it (`got/<conv>/<message>/<account>`) and first read it
/// (`readby/...`), each a time of which THE EARLIEST HOLDS. They are state
/// like everything two devices of one account agree on, because the tick
/// of a message that went over a channel is the channel's `ack`, which is
/// no envelope that could be kept and handed on.
pub fn tick_key(conv: &Id, id: &Id, account: Account, read: bool) -> String {
    format!(
        "{}{}/{}/{}",
        if read { state::READ_BY } else { state::GOT },
        hex(conv),
        hex(id),
        name(account)
    )
}

/// The key of a REACTION: `react/<conv>/<message>/<account>/<emoji>`; its
/// value a packed `wire::Reacted` (put or taken back, and when its author
/// did so). WHAT ITS AUTHOR SAID LAST HOLDS.
pub fn react_key(conv: &Id, id: &Id, by: Account, emoji: &str) -> String {
    format!(
        "{}{}/{}/{}/{emoji}",
        state::REACT,
        hex(conv),
        hex(id),
        name(by)
    )
}

/// What a key of a tick or a reaction names after its conversation: the
/// message, the account, and (a reaction's) the emoji.
fn parts_of(key: &str) -> Option<(Id, Account, &str)> {
    let mut parts = key.splitn(5, '/').skip(2);
    let id = id_of(parts.next()?).ok()?;
    let by = account(parts.next()?).ok()?;
    Some((id, by, parts.next().unwrap_or_default()))
}

/// The key of the state entry that says a message was deleted for me.
pub fn del_key(conv: &Id, id: &Id) -> String {
    format!("del/{}/{}", hex(conv), hex(id))
}

/// The conversation a state entry is about (the 32 hex digits after its
/// first `/`); zero: none. Which reconciliation space it is in.
pub fn conv_of_key(key: &str) -> Id {
    key.split('/')
        .nth(1)
        .filter(|part| part.len() == 32)
        .and_then(|part| id_of(part).ok())
        .unwrap_or([0; 16])
}

/// How many of the newest messages of a conversation are looked at to count the unread ones again.
const UNREAD_WINDOW: u32 = 512;

/// A conversation's unread count, counted again from what was read on any
/// device: the messages of others (among the newest [`UNREAD_WINDOW`])
/// that have no `seen/` entry.
async fn recount_unread(keyring: &Keyring, conv: &Id) -> Result<()> {
    let Some((count, me)) = with(|core| core.convs.get(conv).map(|row| (row.count, core.me)))
    else {
        return Ok(());
    };
    let mut unread = 0;
    let mut chunk = (u32::MAX, ChunkRow::default());
    for seq in count.saturating_sub(UNREAD_WINDOW)..count {
        if chunk.0 != seq / CHUNK {
            chunk = (seq / CHUNK, read_chunk(keyring, conv, seq / CHUNK).await?);
        }
        if let Some(msg) = chunk.1.messages.get((seq % CHUNK) as usize) {
            let counts = msg.from != me && !msg.deleted && counts_unread(msg);
            if counts && !with(|core| core.flag(&seen_key(conv, &msg.id))) {
                unread += 1;
            }
        }
    }
    let moved = with(|core| {
        core.convs
            .get_mut(conv)
            .is_some_and(|row| std::mem::replace(&mut row.unread, unread) != unread)
    });
    if moved {
        save_conv(keyring, conv).await?;
    }
    Ok(())
}

/// STATE ENTRIES FROM ANOTHER DEVICE OF THE ACCOUNT (a verified channel
/// between two devices that hold the same keys): merged into the map, kept,
/// and what each means is done here too: a message deleted there is deleted
/// here, a request accepted there is accepted here, a conversation declined
/// there goes here, what was read there is read here. Under the lock.
pub async fn merge_state(keyring: &Keyring, entries: &[wire::Entry]) -> Result<()> {
    let changed_entries =
        with(|core| core.state.as_mut().map(|state| state.merge(entries))).unwrap_or_default();
    let mut touched: BTreeSet<Id> = BTreeSet::new();
    let mut recount: BTreeSet<Id> = BTreeSet::new();
    for entry in changed_entries {
        store::put::<store::State>(
            keyring,
            entry.key.as_bytes(),
            &store::pack(&StateRow {
                entry: entry.clone(),
            }),
        )
        .await?;
        let conv = conv_of_key(&entry.key);
        let what = entry.key.split('/').next().unwrap_or_default();
        match what {
            "del" if !entry.deleted => {
                if let Some(id) = entry
                    .key
                    .split('/')
                    .nth(2)
                    .and_then(|part| id_of(part).ok())
                {
                    erase_message(keyring, &conv, &id).await?;
                    recount.insert(conv);
                }
            }
            "accept" if !entry.deleted => {
                if with(|core| {
                    core.convs
                        .get_mut(&conv)
                        .map(|row| std::mem::replace(&mut row.request, false))
                }) == Some(true)
                {
                    save_conv(keyring, &conv).await?;
                }
            }
            "block" if !entry.deleted => forget_conv(keyring, &conv).await?,
            "safety" if !entry.deleted => {
                if with(|core| {
                    core.convs
                        .get_mut(&conv)
                        .map(|row| std::mem::replace(&mut row.safety, false))
                }) == Some(true)
                {
                    save_conv(keyring, &conv).await?;
                }
            }
            "seen" => {
                recount.insert(conv);
            }
            // A TICK under a message of mine, learned on another device of mine: it is under it here too.
            "got" | "readby" if !entry.deleted => {
                if let Some((id, by, _)) = parts_of(&entry.key) {
                    let me = with(|core| core.me);
                    update(keyring, &conv, &id, |msg| {
                        receipt_in(msg, me, by, what == "readby")
                    })
                    .await?;
                }
            }
            // A REACTION as its author last said it.
            "react" => {
                if let (Some((id, by, emoji)), Some(said)) =
                    (parts_of(&entry.key), state::reacted(&entry))
                {
                    update(keyring, &conv, &id, |msg| react_in(msg, by, emoji, said.on)).await?;
                }
            }
            // WHAT BECAME OF A CALL, as another device of mine says it (the greater word holds): its line.
            "call" => {
                if let Some(id) = entry
                    .key
                    .split('/')
                    .nth(2)
                    .and_then(|part| id_of(part).ok())
                {
                    call_line(keyring, &conv, &id).await?;
                    recount.insert(conv);
                }
            }
            // A line first arrived, on another device of mine, earlier than it says or than it did here: its place.
            "at" => {
                if let Some(id) = entry
                    .key
                    .split('/')
                    .nth(2)
                    .and_then(|part| id_of(part).ok())
                {
                    put_again(keyring, &conv, &id).await?;
                }
            }
            _ => {}
        }
        touched.insert(conv);
    }
    for conv in &recount {
        recount_unread(keyring, conv).await?;
    }
    for conv in touched {
        changed(&conv);
    }
    Ok(())
}

/// Nothing of a message stays on this device but its place and that it
/// was seen (it was deleted for me, here or on another device of mine).
/// Whether it was here.
pub async fn erase_message(keyring: &Keyring, conv: &Id, id: &Id) -> Result<bool> {
    let Some(msg) = find(keyring, conv, id).await? else {
        return Ok(false);
    };
    if msg.deleted {
        return Ok(true);
    }
    for index in 0..msg.attachments.len() {
        store::erase::<store::Attach>(keyring, &store::key_attach(conv, id, index as u32)).await?;
    }
    update(keyring, conv, id, |msg| {
        *msg = Msg {
            id: msg.id,
            from: msg.from,
            sent_ms: msg.sent_ms,
            kind: msg.kind,
            state: msg.state,
            deleted: true,
            ..Msg::default()
        };
        true
    })
    .await?;
    store::put::<store::Env>(keyring, &store::key_env(msg.from, id), &[]).await?;
    if with(|core| core.outbox.remove(id).is_some()) {
        store::erase::<store::Outbox>(keyring, id).await?;
    }
    let count = with(|core| core.convs.get(conv).map_or(0, |row| row.count));
    if loc(keyring, conv, id).await? == Some(count.saturating_sub(1)) {
        with(|core| core.convs.get_mut(conv).map(|row| row.last_text.clear()));
        save_conv(keyring, conv).await?;
    }
    Ok(true)
}

/// Everything of a conversation on this device goes (its request was
/// declined, here or on another device of mine).
pub async fn forget_conv(keyring: &Keyring, conv: &Id) -> Result<()> {
    let Some(row) = with(|core| core.convs.get(conv).cloned()) else {
        return Ok(());
    };
    for n in 0..row.count.div_ceil(CHUNK) {
        for msg in read_chunk(keyring, conv, n).await?.messages {
            for index in 0..msg.attachments.len() {
                store::erase::<store::Attach>(
                    keyring,
                    &store::key_attach(conv, &msg.id, index as u32),
                )
                .await?;
            }
            store::erase::<store::Loc>(keyring, &store::key_loc(conv, &msg.id)).await?;
            store::put::<store::Env>(keyring, &store::key_env(msg.from, &msg.id), &[]).await?;
        }
        store::erase::<store::Chunk>(keyring, &store::key_chunk(conv, n)).await?;
    }
    forget_pictures(keyring, conv).await?;
    with(|core| {
        core.convs.remove(conv);
        core.due.retain(|due| due.conv != *conv);
    });
    save_due(keyring).await?;
    save_conv(keyring, conv).await
}

pub async fn save_due(keyring: &Keyring) -> Result<()> {
    let rows = with(|core| DueRows {
        rows: core.due.clone(),
    });
    store::put::<store::Meta>(keyring, store::META_DUE, &store::pack(&rows)).await
}

/// Notes receipts owed to `to` for messages of `conv`.
pub async fn owe(
    keyring: &Keyring,
    conv: &Id,
    to: Account,
    delivered: &[Id],
    read: &[Id],
) -> Result<()> {
    if delivered.is_empty() && read.is_empty() {
        return Ok(());
    }
    // WHERE A VERIFIED CHANNEL TO THAT ACCOUNT IS OPEN the receipt goes over it, now, with no transaction
    // (as any message does: acknowledged on the channel, or mailed if it is not within ten seconds).
    if direct::routable(&[to]) && with(|core| core.my_version()) != 0 {
        for (delivered, read) in delivered
            .chunks(wire::MAX_RECEIPT_IDS)
            .map(|ids| (ids, &[][..]))
            .chain(read.chunks(wire::MAX_RECEIPT_IDS).map(|ids| (&[][..], ids)))
        {
            let body = Body::Receipt(wire::Receipt {
                delivered: delivered.to_vec(),
                read: read.to_vec(),
            });
            send_body(keyring, conv, body, vec![to], false).await?;
        }
        return Ok(());
    }
    with(|core| {
        let at = match core
            .due
            .iter()
            .position(|row| row.conv == *conv && row.to == to)
        {
            Some(at) => at,
            None => {
                core.due.push(DueRow {
                    conv: *conv,
                    to,
                    ..DueRow::default()
                });
                core.due.len() - 1
            }
        };
        let row = &mut core.due[at];
        for id in delivered {
            if !row.delivered.contains(id) && row.delivered.len() < wire::MAX_RECEIPT_IDS {
                row.delivered.push(*id);
            }
        }
        for id in read {
            if !row.read.contains(id) && row.read.len() < wire::MAX_RECEIPT_IDS {
                row.read.push(*id);
            }
        }
    });
    save_due(keyring).await
}

// --------------------------------------------------------------- receiving

/// What the receive rules ask of the store.
struct Look<'a> {
    core: &'a Core,
    /// The key version the envelope says its sender signed with.
    from: Account,
    from_version: u32,
}

impl Lookup for Look<'_> {
    fn pin(&self, account: Account) -> Option<PinnedKey> {
        // An envelope sealed before its sender's keys changed is checked
        // under the version it names, where that version was pinned here.
        if account == self.from {
            if let Some(pin) = self.core.pin_at(account, self.from_version) {
                return Some(pin);
            }
        }
        self.core.pin(account)
    }
    fn pin_at(&self, account: Account, version: u32) -> Option<PinnedKey> {
        self.core.pin_at(account, version)
    }
    fn membership(&self, conv: &Id, account: Account) -> Membership {
        match self.core.groups.get(conv) {
            Some(group) => Membership::Group(group.is_member(account)),
            None if self.core.convs.contains_key(conv) => Membership::Dm,
            None => Membership::Unknown,
        }
    }
    /// (The replay set is a table: it is asked after the rules, in [`place`].)
    fn seen(&self, _from: Account, _id: &Id) -> bool {
        false
    }
}

/// Why an envelope this device has already is dropped.
pub const COPY: &str = "a copy";

/// What became of an envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    Stored,
    /// Not kept, and why.
    Dropped(&'static str),
    /// Kept aside until the group's operations arrive.
    Held,
}

/// One mail of the chain's mailbox: placed, and then acknowledged (so that
/// the chain's row goes) whatever became of it. Only a failure of the
/// device's store or of the node leaves it in the mailbox, for another try.
/// Where an envelope came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The chain's mailbox: it is acknowledged there, and a `delivered` receipt is owed.
    Mailbox,
    /// A verified channel to a device of this other account: only mail
    /// that account itself sealed is taken; the channel's `Ack` says
    /// delivered, so no receipt is owed for that.
    Peer(Account),
    /// A verified channel to another device of the user's own account:
    /// what that device sent or received. Nothing is owed to anybody for
    /// it, and it is not passed on to the user's other devices again.
    Own,
}

/// WHAT THE VAULT SAID OF SLOTS ASKED AHEAD (a page of the inbox, in one
/// call: [`ahead`]): a slot's secret by its one-time key and its context.
pub type Secrets = BTreeMap<([u8; 33], Vec<u8>), [u8; 32]>;

pub async fn process(mail: Option<u64>, bytes: &[u8]) {
    process_with(mail, bytes, &Secrets::new()).await
}

pub async fn process_with(mail: Option<u64>, bytes: &[u8], secrets: &Secrets) {
    let Ok(keyring) = keyring() else { return };
    let guard = lock().await;
    let mut id = None;
    let placed = place_inner(
        &keyring,
        bytes,
        Carrier::Mailbox,
        Source::Mailbox,
        &mut id,
        secrets,
    )
    .await;
    match placed {
        Ok(placed) => {
            if let Placed::Dropped(why) = placed {
                pcp::log(&format!("chat: an envelope was dropped: {why}"));
            }
            if let Some(id) = mail {
                with(|core| {
                    if !core.acks.contains(&id) {
                        core.acks.push(id);
                        core.acks_at = pcp::now_ms().max(1);
                    }
                });
                want_sync();
            }
        }
        Err(error) => pcp::log(&format!("chat: an envelope could not be placed: {error}")),
    }
    drop(guard);
}

/// THE FIRST STEP of the receive rules, which asks no vault: the envelope's
/// signature under its sender's pinned keys, then this account's slot.
pub(crate) fn check(sealed: &Sealed, kind: Kind) -> std::result::Result<MySlot, Reject> {
    with(|core| {
        receive::check(
            core.me,
            sealed,
            &Look {
                core,
                from: sealed.from,
                from_version: sealed.from_version,
            },
            kind,
        )
    })
}

/// THE SECOND STEP, with the secret the vault gave for the slot: the
/// envelope is opened and the rules decide.
pub(crate) fn finish(sealed: &Sealed, slot: &MySlot, secret: &[u8; 32]) -> Received {
    with(|core| {
        receive::finish(
            core.me,
            sealed,
            slot,
            secret,
            &Look {
                core,
                from: sealed.from,
                from_version: sealed.from_version,
            },
        )
    })
}

/// [`check`]; where the envelope names a version of its sender's roots
/// that is not pinned here, the sender's roots are read again, once.
pub(crate) async fn check_again(
    keyring: &Keyring,
    sealed: &Sealed,
    kind: Kind,
) -> Result<std::result::Result<MySlot, Reject>> {
    let slot = check(sealed, kind);
    if !matches!(slot, Err(Reject::Open(OpenError::WrongKeyVersion))) {
        return Ok(slot);
    }
    if let Some(row) = chain_keys(&[sealed.from]).await?.remove(0) {
        take_row(keyring, sealed.from, &row).await?;
    }
    Ok(check(sealed, kind))
}

fn why_rejected(reject: Reject) -> &'static str {
    match reject {
        Reject::Open(OpenError::BadSignature) => {
            "its signature does not verify under the sender's pinned key"
        }
        Reject::Open(OpenError::WrongKeyVersion) => {
            "it names a version of its sender's key roots that is not pinned"
        }
        Reject::Open(OpenError::NotForMe) => "it has no slot for this account",
        Reject::Open(_) => "it does not open",
        Reject::UnknownSender => "its sender has published no key roots",
        Reject::WrongConversation => "it is not of the conversation with its sender",
        _ => "it is not something its sender may send here",
    }
}

/// ONE CALL OF THE VAULT FOR A PAGE OF THE INBOX. Every mail of the page
/// is looked at without a key: the envelope, its sender's pinned keys
/// (read from the chain, in one question, for senders not pinned yet), its
/// signature. The slots of those whose signature verifies are asked of the
/// vault together. An envelope that is not one, of another suite, unsigned
/// or not for this account is not asked about at all; [`place`] drops it.
pub async fn ahead(keyring: &Keyring, bodies: &[&[u8]]) -> Result<Secrets> {
    // (Each with the kind its own envelope's header says: mail of before version 4 is still in inboxes.)
    let sealed: Vec<(Sealed, Kind)> = bodies
        .iter()
        .filter_map(|bytes| match schema::open(Carrier::Mailbox, bytes) {
            Ok((ChatWire::Mail(sealed), _)) if sealed.suite == wire::SUITE_ROOTS => {
                Some((sealed, Kind::Mail.of(schema::version_of(bytes))))
            }
            _ => None,
        })
        .collect();
    if sealed.is_empty() {
        return Ok(Secrets::new());
    }
    let _guard = lock().await;
    let senders: Vec<Account> = sealed.iter().map(|(sealed, _)| sealed.from).collect();
    pin_missing(keyring, &senders).await?;
    let mut slots: Vec<MySlot> = Vec::new();
    for (sealed, kind) in &sealed {
        if let Ok(slot) = check(sealed, *kind) {
            if !slots.contains(&slot) {
                slots.push(slot);
            }
        }
    }
    if slots.is_empty() {
        return Ok(Secrets::new());
    }
    let secrets = keyring.secrets(&slots.iter().collect::<Vec<_>>()).await?;
    Ok(slots
        .into_iter()
        .zip(secrets)
        .map(|(slot, secret)| ((slot.eph, slot.context), secret))
        .collect())
}

/// Runs the receive rules on one envelope of Chat's message schema that
/// came by `carrier` and holds mail, and applies what they accept. Under
/// the lock. THE ENVELOPE FIRST (`schema::open`): Chat's own, a type of
/// the schema that rides this carrier, sealed exactly where declared, and
/// no call's half where things are kept. Anything else is dropped: a bare
/// packed `Sealed`, which is what the mailbox carried before the schema,
/// is not an envelope and is dropped (and acknowledged) like any other,
/// AND SO IS MAIL OF THE SUITE BEFORE THIS ONE (`suite` 1): it is
/// not read, by no path. THEN THE SIGNATURE, under the sender's pinned
/// keys; only then is the vault asked for this account's slot.
pub async fn place(keyring: &Keyring, bytes: &[u8], carrier: Carrier) -> Result<Placed> {
    Ok(place_from(keyring, bytes, carrier, Source::Mailbox)
        .await?
        .0)
}

/// [`place`], saying where the envelope came from. Also the id of the
/// message it holds, where its sender's signature verified and it opened
/// (what a channel's `Ack` names).
pub async fn place_from(
    keyring: &Keyring,
    bytes: &[u8],
    carrier: Carrier,
    source: Source,
) -> Result<(Placed, Option<Id>)> {
    let mut id = None;
    let placed = place_inner(keyring, bytes, carrier, source, &mut id, &Secrets::new()).await?;
    Ok((placed, id))
}

async fn place_inner(
    keyring: &Keyring,
    bytes: &[u8],
    carrier: Carrier,
    source: Source,
    accepted: &mut Option<Id>,
    secrets: &Secrets,
) -> Result<Placed> {
    let sealed = match schema::open(carrier, bytes) {
        Ok((ChatWire::Mail(sealed), _)) => sealed,
        Ok(_) => return Ok(Placed::Dropped("not mail")),
        Err(schema::Refused::TooLarge) => {
            return Ok(Placed::Dropped("more bytes than its carrier takes"))
        }
        Err(schema::Refused::WrongCarrier(_)) => {
            return Ok(Placed::Dropped("a type that does not come by this carrier"))
        }
        Err(schema::Refused::Message(_)) => {
            return Ok(Placed::Dropped("not an envelope of Chat's message schema"))
        }
    };
    if sealed.suite != wire::SUITE_ROOTS {
        return Ok(Placed::Dropped("a suite this build does not have"));
    }
    let from = sealed.from;
    let me = with(|core| core.me);
    if matches!(source, Source::Peer(account) if account != from) {
        return Ok(Placed::Dropped(
            "over a channel, mail that the account at its other end did not seal",
        ));
    }
    if !pin_missing(keyring, &[from]).await?.is_empty() {
        return Ok(Placed::Dropped("its sender has published no key roots"));
    }
    // THE FIRST STEP: no vault is asked about an envelope its sender did not sign.
    // (AS THE KIND ITS ENVELOPE'S HEADER NAMES: mail a sender at schema version 2 or 3 sealed is `chat/mail/2`,
    // the packed message itself; from version 4 it is `chat/mail/4`, a frame. Never a guess from the bytes.)
    let slot = match check_again(keyring, &sealed, Kind::Mail.of(schema::version_of(bytes))).await?
    {
        Ok(slot) => slot,
        Err(reject) => return Ok(Placed::Dropped(why_rejected(reject))),
    };
    // THE VAULT: the slot's secret (asked ahead with its page of the inbox; else now).
    let secret = match secrets.get(&(slot.eph, slot.context.clone())) {
        Some(secret) => *secret,
        None => keyring.secret(&slot).await?,
    };
    let mut again = true;
    let message = loop {
        match finish(&sealed, &slot, &secret) {
            Received::Accepted(message) => break message,
            Received::Duplicate => return Ok(Placed::Dropped(COPY)),
            Received::Rejected(Reject::NotMember | Reject::UnknownConversation) if again => {
                // It may bring a group's log whose authors have no key
                // pinned here yet: theirs are pinned, and it is tried again.
                again = false;
                match seal::finish(&sealed, &slot, &secret).ok() {
                    Some(Message {
                        body: Body::Group(ops),
                        ..
                    }) => pin_authors(keyring, &ops.ops).await?,
                    Some(Message {
                        body: Body::Picture(picture),
                        ..
                    }) => pin_authors(keyring, std::slice::from_ref(&picture.op)).await?,
                    _ => {}
                }
            }
            Received::Rejected(Reject::NotMember | Reject::UnknownConversation) => {
                hold(keyring, bytes).await?;
                return Ok(Placed::Held);
            }
            Received::Rejected(reject) => return Ok(Placed::Dropped(why_rejected(reject))),
        }
    };

    *accepted = Some(message.id);
    let env = store::key_env(from, &message.id);
    if store::get::<store::Env>(keyring, &env).await?.is_some() {
        return Ok(Placed::Dropped(COPY));
    }
    let conv = message.conv;
    if with(|core| core.flag(&state_key("block", &conv))) {
        store::put::<store::Env>(keyring, &env, &[]).await?;
        return Ok(Placed::Dropped("its conversation was declined"));
    }
    if with(|core| core.flag(&del_key(&conv, &message.id))) {
        store::put::<store::Env>(keyring, &env, &[]).await?;
        return Ok(Placed::Dropped(
            "it was deleted on another device of this account",
        ));
    }
    // THE USER'S OTHER OPEN DEVICES get what this one takes (not what one of them brought).
    // (Not a receipt or a reaction: what those say is state, which those devices get as state.)
    if source != Source::Own
        && !matches!(
            message.body,
            Body::Intro(_) | Body::Own(_) | Body::Receipt(_) | Body::React(_)
        )
    {
        direct::push_own(bytes);
    }
    // The other account of a conversation of two.
    let peer = if from == me {
        sealed
            .slots
            .iter()
            .map(|slot| slot.to)
            .find(|to| conv::dm(me, *to) == conv)
    } else {
        Some(from)
    };
    let is_group = with(|core| core.groups.contains_key(&conv));
    let keep = match &message.body {
        Body::Text(text) => {
            if !is_group {
                let Some(peer) = peer else {
                    return Ok(Placed::Dropped("it is of no conversation here"));
                };
                ensure_dm(keyring, peer, from == me).await?;
            }
            // (A copy of what another device of mine sent: who it went to, from its signed slots.)
            let to: Vec<Account> = if from == me {
                sealed
                    .slots
                    .iter()
                    .map(|slot| slot.to)
                    .filter(|to| *to != me)
                    .collect()
            } else {
                Vec::new()
            };
            incoming_text(keyring, from, &message, text, source, to).await?;
            true
        }
        // A CALL THAT REACHED NO DEVICE OF THIS ACCOUNT (none was open): its caller says so by the mailbox. It is
        // kept as what became of that call (state, as a call that rang here is), and its line is drawn from that.
        Body::Missed(missed) => {
            if from == me {
                return Ok(Placed::Dropped("a missed call of this account's own"));
            }
            if !is_group {
                let Some(peer) = peer else {
                    return Ok(Placed::Dropped("it is of no conversation here"));
                };
                ensure_dm(keyring, peer, false).await?;
            }
            call_log(
                keyring,
                &conv,
                &missed.call,
                wire::CallLog {
                    from,
                    video: missed.video,
                    outcome: wire::call_outcome::MISSED,
                    at_ms: message.sent_ms.min(pcp::now_ms()),
                    secs: 0,
                    peer: if is_group { 0 } else { from },
                },
            )
            .await?;
            true
        }
        // (A call's signal comes in its own envelopes, live: never as mail.)
        Body::Call(_) => return Ok(Placed::Dropped("a call's signal is no mail")),
        Body::React(said) => {
            if said.emoji.is_empty() {
                return Ok(Placed::Dropped("a reaction with no emoji"));
            }
            // (When its author said it: by the author's clock, and never later than now.)
            if react(
                keyring,
                &conv,
                &said.target,
                from,
                &said.emoji,
                said.on,
                message.sent_ms.min(pcp::now_ms()),
            )
            .await?
            {
                changed(&conv);
            }
            false
        }
        Body::Receipt(receipt) => {
            let mut any = false;
            let at = message.sent_ms.min(pcp::now_ms());
            for (ids, read) in [(&receipt.delivered, false), (&receipt.read, true)] {
                for id in ids {
                    any |= tick(keyring, &conv, id, from, read, at).await?;
                }
            }
            if any {
                changed(&conv);
            }
            false
        }
        Body::Group(GroupOps { ops }) => {
            return placed_ops(
                keyring,
                &conv,
                from,
                source != Source::Own,
                ops,
                None,
                &env,
                bytes,
            )
            .await
        }
        Body::Picture(GroupPicture { op, bytes: picture }) => {
            return placed_ops(
                keyring,
                &conv,
                from,
                source != Source::Own,
                std::slice::from_ref(op),
                Some(picture),
                &env,
                bytes,
            )
            .await
        }
        // Introductions and own-device state come with the direct carrier.
        Body::Intro(_) | Body::Own(_) => false,
    };
    store::put::<store::Env>(keyring, &env, if keep { bytes } else { &[] }).await?;
    Ok(Placed::Stored)
}

/// Membership operations that an accepted envelope brought, and with a
/// `Body::Picture` the bytes its one operation names.
#[allow(clippy::too_many_arguments)]
async fn placed_ops(
    keyring: &Keyring,
    conv: &Id,
    from: Account,
    here: bool,
    ops: &[SignedOp],
    picture: Option<&Vec<u8>>,
    env: &[u8],
    bytes: &[u8],
) -> Result<Placed> {
    let done = apply_ops(keyring, conv, from, here, ops).await?;
    if done.gap {
        // Operations before these are missing here.
        hold(keyring, bytes).await?;
        return Ok(Placed::Held);
    }
    store::put::<store::Env>(keyring, env, bytes).await?;
    if let (Some(picture), [op]) = (picture, ops) {
        take_picture(keyring, conv, op, picture).await?;
    }
    if !done.redo.is_empty() {
        reissue(keyring, conv, done.redo).await?;
    }
    if done.any {
        retry_held(keyring).await?;
    }
    Ok(Placed::Stored)
}

/// THE BYTES OF A GROUP'S PICTURE ARE KEPT ONLY WHERE A SIGNED OPERATION
/// NAMES THEM: `op` must be in the group's log here (it applied, now or
/// before, as every operation does: its author a member, its signature
/// under the author's pinned key) and `bytes` must have the SHA-256 and the
/// size it says. Anything else is dropped, and the group shows its
/// generated picture until the right bytes come.
async fn take_picture(keyring: &Keyring, conv: &Id, op: &SignedOp, bytes: &[u8]) -> Result<()> {
    let What::Picture(named) = &op.op.what else {
        return Ok(());
    };
    let in_log = with(|core| {
        core.groups
            .get(conv)
            .is_some_and(|group| group.log().get(op.op.seq as usize) == Some(op))
    });
    if !in_log || bytes.len() > wire::MAX_PICTURE_BYTES || !named.names(bytes) {
        pcp::log("chat: a group picture's bytes were dropped: no operation of the group's log here names them");
        return Ok(());
    }
    keep_picture(keyring, conv, named, bytes).await?;
    changed(conv);
    Ok(())
}

/// Keeps a picture's bytes (the caller has checked that `named` names them).
pub async fn keep_picture(
    keyring: &Keyring,
    conv: &Id,
    named: &PictureRef,
    bytes: &[u8],
) -> Result<()> {
    let row = PicRow {
        conv: *conv,
        hash: named.hash,
        mime: named.mime.clone(),
        bytes: bytes.to_vec(),
    };
    store::put::<store::Pic>(
        keyring,
        &store::key_pic(conv, &named.hash),
        &store::pack(&row),
    )
    .await?;
    with(|core| core.pictures.insert((*conv, named.hash)));
    Ok(())
}

/// The bytes of a picture of the group that are on this device.
pub async fn picture_bytes(
    keyring: &Keyring,
    conv: &Id,
    hash: &[u8; 32],
) -> Result<Option<PicRow>> {
    match store::get::<store::Pic>(keyring, &store::key_pic(conv, hash)).await? {
        Some(plain) => Ok(Some(store::unpack(&plain)?)),
        None => Ok(None),
    }
}

/// Everything of a group's pictures on this device goes (its request was declined).
pub async fn forget_pictures(keyring: &Keyring, conv: &Id) -> Result<()> {
    let held: Vec<[u8; 32]> = with(|core| {
        core.pictures
            .iter()
            .filter(|held| held.0 == *conv)
            .map(|held| held.1)
            .collect()
    });
    for hash in held {
        store::erase::<store::Pic>(keyring, &store::key_pic(conv, &hash)).await?;
        with(|core| core.pictures.remove(&(*conv, hash)));
    }
    Ok(())
}

async fn incoming_text(
    keyring: &Keyring,
    from: Account,
    message: &Message,
    text: &wire::Text,
    source: Source,
    to: Vec<Account>,
) -> Result<()> {
    let conv = message.conv;
    if loc(keyring, &conv, &message.id).await?.is_some() {
        return Ok(());
    }
    let me = with(|core| core.me);
    let reply_preview = match &text.reply_to {
        Some(target) => find(keyring, &conv, target)
            .await?
            .filter(|msg| !msg.deleted)
            .map(|msg| preview(&msg.text)),
        None => None,
    };
    if source != Source::Own {
        arrived(keyring, &conv, &message.id, message.sent_ms).await?;
    }
    let mut line = Msg {
        id: message.id,
        from,
        sent_ms: message.sent_ms,
        kind: code::TEXT,
        text: text.text.clone(),
        reply_to: text.reply_to,
        reply_preview,
        attachments: text
            .attachments
            .iter()
            .map(|a| AttMeta {
                name: a.name.clone(),
                mime: a.mime.clone(),
                size: a.bytes.len() as u32,
            })
            .collect(),
        // (A note to myself that another device of mine wrote: there is nobody else to read it.)
        state: if conv == conv::dm(me, me) {
            code::READ
        } else {
            code::SENT
        },
        to,
        ..Msg::default()
    };
    // (What the account's state knows of it already, from another device of mine: its ticks, its reactions.)
    with(|core| dress(core, &conv, &mut line));
    let bytes: Vec<Vec<u8>> = text.attachments.iter().map(|a| a.bytes.clone()).collect();
    // (Read already, on another device of mine, before it came here: not unread.)
    let unread = from != me && !with(|core| core.flag(&seen_key(&conv, &message.id)));
    append(keyring, &conv, line, &bytes, unread).await?;
    // A receipt is never sent for a conversation that is still a request. NOR FOR WHAT A CHANNEL BROUGHT: the
    // channel's own `Ack` says it is stored here, and what another device of mine brought it has answered for.
    if source == Source::Mailbox
        && from != me
        && !with(|core| core.convs.get(&conv).is_none_or(|row| row.request))
    {
        owe(keyring, &conv, from, &[message.id], &[]).await?;
    }
    changed(&conv);
    Ok(())
}

/// A TICK: `account` has (or, with `read`, has read) the message `id` of
/// the user's own, at `at_ms`. It is written to the account's state (the
/// earliest time holds, and every device of the account gets it) and put
/// under the message here. A tick for a message that is here and is not
/// the user's to that account is nobody's; one for a message that is NOT
/// here (yet: another device of mine sent it) is kept, and is under the
/// message when it comes ([`dress`]). Whether the line changed. Under the lock.
pub async fn tick(
    keyring: &Keyring,
    conv: &Id,
    id: &Id,
    account: Account,
    read: bool,
    at_ms: u64,
) -> Result<bool> {
    let me = with(|core| core.me);
    if find(keyring, conv, id)
        .await?
        .is_some_and(|msg| msg.from != me || !msg.to.contains(&account))
    {
        return Ok(false);
    }
    if !set_state(
        keyring,
        &tick_key(conv, id, account, read),
        Some(&at_ms.to_le_bytes()),
    )
    .await?
    {
        return Ok(false);
    }
    update(keyring, conv, id, |msg| receipt_in(msg, me, account, read)).await
}

/// A REACTION as `by` said it at `at_ms`: written to the account's state,
/// where what its author said LAST holds (so one that was put and taken
/// back is taken back whichever was heard first, on every device), and
/// done to the message here if this is the last said. Whether the line
/// changed. Under the lock.
pub async fn react(
    keyring: &Keyring,
    conv: &Id,
    target: &Id,
    by: Account,
    emoji: &str,
    on: bool,
    at_ms: u64,
) -> Result<bool> {
    let value = wire::pack(&wire::Reacted { at_ms, on })
        .map_err(|_| Error::new("a reaction is fixed-size"))?;
    if !set_state(keyring, &react_key(conv, target, by, emoji), Some(&value)).await? {
        return Ok(false);
    }
    update(keyring, conv, target, |msg| react_in(msg, by, emoji, on)).await
}

/// A reaction of the user's own, now: later than anything a device of the
/// account wrote down for it before (a device whose clock ran ahead).
pub async fn react_mine(
    keyring: &Keyring,
    conv: &Id,
    target: &Id,
    emoji: &str,
    on: bool,
) -> Result<bool> {
    let me = with(|core| core.me);
    let held = with(|core| {
        core.state
            .as_ref()
            .and_then(|state| state.said(&react_key(conv, target, me, emoji)))
    });
    let at = pcp::now_ms().max(held.map_or(0, |said| said.at_ms.saturating_add(1)));
    react(keyring, conv, target, me, emoji, on, at).await
}

/// A LINE THAT IS PUT IN NOW IS GIVEN WHAT THE ACCOUNT'S STATE ALREADY
/// KNOWS OF IT (it was learned on another device of the account before the
/// message itself came here): the ticks under a message of the user's own,
/// and the reactions as their authors last said them.
fn dress(core: &Core, conv: &Id, msg: &mut Msg) {
    let Some(known) = core.state.as_ref() else {
        return;
    };
    if msg.from == core.me {
        for to in msg.to.clone() {
            if known.time(&tick_key(conv, &msg.id, to, true)).is_some() {
                receipt_in(msg, core.me, to, true);
            } else if known.time(&tick_key(conv, &msg.id, to, false)).is_some() {
                receipt_in(msg, core.me, to, false);
            }
        }
    }
    let of_it = format!("{}{}/{}/", state::REACT, hex(conv), hex(&msg.id));
    for entry in known.prefix(&of_it) {
        if let (Some((_, by, emoji)), Some(said)) = (parts_of(&entry.key), state::reacted(entry)) {
            if said.on && !emoji.is_empty() {
                react_in(msg, by, emoji, true);
            }
        }
    }
}

/// Puts or takes back one reaction on a line. The reactions are kept in
/// ONE ORDER (by emoji, and who by account), so that two devices that
/// learned them in different orders show the same.
pub fn react_in(msg: &mut Msg, by: Account, emoji: &str, on: bool) -> bool {
    let changed = react_one(msg, by, emoji, on);
    if changed {
        msg.reactions.sort_by(|a, b| a.emoji.cmp(&b.emoji));
        msg.reactions
            .iter_mut()
            .for_each(|reacted| reacted.by.sort_unstable());
    }
    changed
}

fn react_one(msg: &mut Msg, by: Account, emoji: &str, on: bool) -> bool {
    if msg.deleted {
        return false;
    }
    let at = msg
        .reactions
        .iter()
        .position(|reacted| reacted.emoji == emoji);
    match (at, on) {
        (Some(at), true) if msg.reactions[at].by.contains(&by) => false,
        (Some(at), true) => {
            msg.reactions[at].by.push(by);
            true
        }
        (None, true) if msg.reactions.len() < 64 => {
            msg.reactions.push(Reacted {
                emoji: emoji.to_string(),
                by: vec![by],
            });
            true
        }
        (Some(at), false) if msg.reactions[at].by.contains(&by) => {
            msg.reactions[at].by.retain(|account| *account != by);
            if msg.reactions[at].by.is_empty() {
                msg.reactions.remove(at);
            }
            true
        }
        _ => false,
    }
}

/// A receipt from `from` for a message of the user's own.
fn receipt_in(msg: &mut Msg, me: Account, from: Account, read: bool) -> bool {
    if msg.from != me || !msg.to.contains(&from) {
        return false;
    }
    let mut any = false;
    if !msg.delivered.contains(&from) {
        msg.delivered.push(from);
        any = true;
    }
    if read && !msg.read.contains(&from) {
        msg.read.push(from);
        any = true;
    }
    // Delivered, or read, when every account it went to said so.
    let state = if msg.to.iter().all(|to| msg.read.contains(to)) {
        code::READ
    } else if msg.to.iter().all(|to| msg.delivered.contains(to)) {
        code::DELIVERED
    } else {
        msg.state
    };
    if state > msg.state && msg.state != code::FAILED
        || msg.state == code::FAILED && state != code::FAILED
    {
        msg.state = state;
        msg.note.clear();
        any = true;
    }
    any
}

// ------------------------------------------------------------------ groups

fn accounts_of(ops: &[SignedOp]) -> Vec<Account> {
    let mut all = Vec::new();
    for op in ops {
        all.push(op.by);
        match &op.op.what {
            What::Create(create) => all.extend_from_slice(&create.members),
            What::Add(members) | What::Remove(members) => all.extend_from_slice(&members.members),
            _ => {}
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// Pins, from the chain, the keys of the accounts a log names that have
/// none pinned here. One that has published no key roots is passed over.
async fn pin_authors(keyring: &Keyring, ops: &[SignedOp]) -> Result<()> {
    let missing: Vec<Account> = with(|core| {
        accounts_of(ops)
            .into_iter()
            .filter(|account| core.pin(*account).is_none())
            .collect()
    });
    let rows = chain_keys(&missing).await?;
    for (account, row) in missing.iter().zip(&rows) {
        if let Some(row) = row {
            take_row(keyring, *account, row).await?;
        }
    }
    Ok(())
}

fn op_line(op: &SignedOp) -> (&'static str, String) {
    let names = |accounts: &[Account]| {
        accounts
            .iter()
            .map(|account| name(*account))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match &op.op.what {
        What::Create(create) => (api::group_note::CREATED, create.name.clone()),
        What::Add(members) => (api::group_note::ADDED, names(&members.members)),
        What::Remove(members) => (api::group_note::REMOVED, names(&members.members)),
        What::Leave => (api::group_note::LEFT, String::new()),
        What::Rename(rename) => (api::group_note::RENAMED, rename.name.clone()),
        What::Picture(picture) => (
            api::group_note::PICTURE,
            if picture.is_none() {
                String::new()
            } else {
                hex(&picture.hash)
            },
        ),
    }
}

#[derive(Default)]
struct OpsDone {
    /// Something was applied.
    any: bool,
    /// An operation was beyond the next: those before it are missing.
    gap: bool,
    /// What operations of the user's own, dropped by a fork, did.
    redo: Vec<What>,
}

/// Applies membership operations that `from` brought, each through
/// `Group::apply` (which checks its place, its author's membership and
/// its signature under the author's pinned key at that version), keeps
/// what changed and writes a line for each. Under the lock.
/// `here`: they reach the account on this device (not from another device of the user's, which wrote down
/// when they arrived).
async fn apply_ops(
    keyring: &Keyring,
    conv: &Id,
    from: Account,
    here: bool,
    ops: &[SignedOp],
) -> Result<OpsDone> {
    pin_authors(keyring, ops).await?;
    let me = with(|core| core.me);
    let mut group =
        with(|core| core.groups.get(conv).cloned()).unwrap_or_else(|| Group::new(*conv));
    let old_len = group.log().len();
    let mut done = OpsDone::default();
    let mut first: Option<usize> = None;
    let mut lines = Vec::new();
    for op in ops {
        let applied =
            with(|core| group.apply(op, |account, version| core.pin_at(account, version)));
        match applied {
            Ok(Applied::New { .. }) => {
                first = Some(first.map_or(op.op.seq as usize, |at| at.min(op.op.seq as usize)));
                lines.push(op.clone());
            }
            Ok(Applied::Replaced { dropped, .. }) => {
                first = Some(first.map_or(op.op.seq as usize, |at| at.min(op.op.seq as usize)));
                lines.push(op.clone());
                done.redo.extend(
                    dropped
                        .into_iter()
                        .filter(|dropped| dropped.by == me)
                        .map(|dropped| dropped.op.what),
                );
            }
            Ok(Applied::Duplicate) => {}
            Err(GroupError::Gap) => {
                done.gap = true;
                break;
            }
            Err(error) => pcp::log(&format!(
                "chat: a group operation was not applied: {error:?}"
            )),
        }
    }
    let Some(first) = first else { return Ok(done) };
    // A group the user was never put in is nobody's business here.
    let had = with(|core| core.convs.contains_key(conv));
    if !had && !group.is_member(me) {
        return Ok(OpsDone::default());
    }
    done.any = true;
    let log = group.log();
    for (seq, op) in log.iter().enumerate().skip(first) {
        let row = OpRow {
            conv: *conv,
            seq: seq as u32,
            op: op.clone(),
        };
        store::put::<store::Ops>(
            keyring,
            &store::key_ops(conv, seq as u32),
            &store::pack(&row),
        )
        .await?;
    }
    for seq in log.len()..old_len {
        store::erase::<store::Ops>(keyring, &store::key_ops(conv, seq as u32)).await?;
    }
    with(|core| {
        let request = !had && from != me && !core.known(from);
        let row = core.convs.entry(*conv).or_insert_with(|| ConvRow {
            id: *conv,
            group: true,
            request,
            ..ConvRow::default()
        });
        row.title = group.name().to_string();
        row.left = !group.is_member(me);
        row.ops = group.log().len() as u32;
        core.groups.insert(*conv, group);
    });
    save_conv(keyring, conv).await?;
    for op in &lines {
        let (note, text) = op_line(op);
        let mut id = [0u8; 16];
        id.copy_from_slice(&group::op_hash(op)[..16]);
        if loc(keyring, conv, &id).await?.is_none() {
            if here {
                arrived(keyring, conv, &id, op.op.at_ms).await?;
            }
            let line = Msg {
                id,
                from: op.by,
                sent_ms: op.op.at_ms,
                kind: code::GROUP,
                text,
                state: code::SENT,
                note: note.to_string(),
                ..Msg::default()
            };
            append(keyring, conv, line, &[], false).await?;
        }
    }
    changed(conv);
    Ok(done)
}

/// Why an operation cannot be made, for the user.
fn refusal(error: GroupError) -> &'static str {
    match error {
        GroupError::NotMember => "you are not a member of this group",
        GroupError::NotAdmin => "only the group's admin removes members",
        GroupError::Full => "a group has at most 32 members",
        GroupError::Invalid => "that cannot be done: a member is named twice, is one already or is none, the name is too long, or the picture is too large or of a kind a group's picture cannot be",
        _ => "that cannot be done to this group now",
    }
}

/// Authors one operation of a group as the user, applies it here as every
/// receiver does, and sends it: to the members before and after, and the
/// whole log to the members it adds. Under the lock.
pub async fn author(keyring: &Keyring, conv: &Id, what: What) -> Result<()> {
    let (mine, group) = (keyring.me, with(|core| core.groups.get(conv).cloned()));
    let (me, version) = (mine.account, mine.version);
    let group = group.unwrap_or_else(|| Group::new(*conv));
    let before = group.members().to_vec();
    // (Its line stands at this time: after the operation before it, as the log has them.)
    let at_ms = send_time(keyring, conv).await?;
    let mut op = group.make_op(me, version, at_ms, what);
    // (An operation over its bounds cannot be packed: there is nothing to sign, and the check below refuses it.)
    if let Some(what) = group::to_sign(&op) {
        op.sig = keyring.sign(&what).await?;
    }
    // The same check every receiver makes, before anything is kept.
    let mut after = group.clone();
    match after.apply(&op, |account, at| {
        (account == me && at == version).then_some(mine)
    }) {
        Ok(Applied::New { .. }) => {}
        Ok(_) => return Err(Error::new(refusal(GroupError::Invalid))),
        Err(error) => return Err(Error::new(refusal(error))),
    }
    let added: Vec<Account> = after
        .members()
        .iter()
        .copied()
        .filter(|account| *account != me && !before.contains(account))
        .collect();
    let others: Vec<Account> = before
        .iter()
        .copied()
        .filter(|account| *account != me)
        .collect();
    // Nobody is added, and nothing is sent, unless every recipient has published its key roots.
    ensure_pins(keyring, &[&added[..], &others[..]].concat()).await?;
    // A PICTURE GOES WITH ITS BYTES, which the caller kept before authoring (`keep_picture`).
    let body = match &op.op.what {
        What::Picture(named) if !named.is_none() => {
            let row = picture_bytes(keyring, conv, &named.hash)
                .await?
                .ok_or_else(|| Error::new("the picture's bytes are not on this device"))?;
            Body::Picture(GroupPicture {
                op: op.clone(),
                bytes: row.bytes,
            })
        }
        _ => Body::Group(GroupOps {
            ops: vec![op.clone()],
        }),
    };
    apply_ops(keyring, conv, me, true, std::slice::from_ref(&op)).await?;
    // (A group of the user alone: the operation is kept here and there is nobody to send it to.)
    if !others.is_empty() {
        send_body(keyring, conv, body, others, false).await?;
    }
    if !added.is_empty() {
        for part in after.log().chunks(wire::MAX_OPS) {
            send_body(
                keyring,
                conv,
                Body::Group(GroupOps { ops: part.to_vec() }),
                added.clone(),
                false,
            )
            .await?;
        }
        // And the group's picture as it is now, after the log that names it: a message of its own, so that
        // neither the log nor the picture is pushed over what the mailbox takes by the other.
        if let Some(current) = after.picture_op() {
            let hash = match &current.op.what {
                What::Picture(named) => named.hash,
                _ => [0; 32],
            };
            if let Some(row) = picture_bytes(keyring, conv, &hash).await? {
                send_body(
                    keyring,
                    conv,
                    Body::Picture(GroupPicture {
                        op: current.clone(),
                        bytes: row.bytes,
                    }),
                    added,
                    false,
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// Operations of the user's own that a fork dropped are issued again, once.
async fn reissue(keyring: &Keyring, conv: &Id, redo: Vec<What>) -> Result<()> {
    for what in redo {
        let mark = chat_core::keys::digest(conv, &psio::to_pssz(&what));
        if !with(|core| core.reissued.insert(mark)) {
            continue;
        }
        if let Err(error) = author(keyring, conv, what).await {
            pcp::log(&format!(
                "chat: an operation that lost a fork was not issued again: {error}"
            ));
        }
    }
    Ok(())
}

// -------------------------------------------------------------------- held

async fn hold(keyring: &Keyring, bytes: &[u8]) -> Result<()> {
    let evicted = with(|core| {
        if core.held.iter().any(|held| held.bytes == bytes) {
            return None;
        }
        core.held.push_back(HeldRow {
            at_ms: pcp::now_ms(),
            bytes: bytes.to_vec(),
        });
        Some(if core.held.len() > MAX_HELD {
            core.held.pop_front()
        } else {
            None
        })
    });
    let Some(evicted) = evicted else {
        return Ok(());
    };
    if let Some(evicted) = evicted {
        store::erase::<store::Held>(keyring, &store::key_held(&evicted.bytes)).await?;
    }
    let row = HeldRow {
        at_ms: pcp::now_ms(),
        bytes: bytes.to_vec(),
    };
    store::put::<store::Held>(keyring, &store::key_held(bytes), &store::pack(&row)).await
}

/// A group's operations arrived: what was held is tried again, each once.
fn retry_held<'a>(keyring: &'a Keyring) -> Pin<Box<dyn Future<Output = Result<()>> + 'a>> {
    Box::pin(async move {
        let held: Vec<HeldRow> = with(|core| core.held.drain(..).collect());
        for row in held {
            store::erase::<store::Held>(keyring, &store::key_held(&row.bytes)).await?;
            // (One that still has no place is held again by `place`.)
            if let Err(error) = place(keyring, &row.bytes, Carrier::Mailbox).await {
                pcp::log(&format!(
                    "chat: a held envelope could not be placed: {error}"
                ));
            }
        }
        Ok(())
    })
}

// ----------------------------------------------------------------- sending

// ------------------------------------------------- the person's settings

const SETTINGS_TABLE: &str = "settings-file";

/// The settings as the account's Files have them: the one sealed file of
/// Chat's folder. None: there is none, Files cannot be read now, or it is
/// not what this account's key sealed.
async fn settings_in_files(keyring: &Keyring) -> Option<store::SettingsFile> {
    let sealed = files::read(api::SETTINGS_FILE).await.ok().flatten()?;
    let plain = chat_core::store::open_row(
        keyring.store_key(),
        SETTINGS_TABLE,
        api::SETTINGS_FILE.as_bytes(),
        &sealed,
    )
    .ok()?;
    store::unpack::<store::SettingsFile>(&plain).ok()
}

/// The settings into the account's Files: one transaction. The room is
/// looked at BEFORE anything is written. `ask`: the person asked for this
/// (`api::files_room`), so where Chat has no room in Files yet, Files puts
/// its own question; without it SAVING ASKS NOTHING and says why it could
/// not. A refusal is in plain words.
pub async fn settings_to_files(
    keyring: &Keyring,
    file: &store::SettingsFile,
    ask: bool,
) -> Result<ipfs_client_api::apps::Usage> {
    let sealed = chat_core::store::seal_row(
        keyring.store_key(),
        SETTINGS_TABLE,
        api::SETTINGS_FILE.as_bytes(),
        &store::pack(file),
        &rand::bytes::<12>()?,
    )
    .map_err(|_| Error::new("the settings could not be sealed"))?;
    let need = sealed.len() as u64;
    let usage = if ask {
        files::make_room(need, "your settings").await?
    } else {
        let usage = files::usage().await?;
        if !usage.granted {
            return Err(Error::new("Chat has no room in your Files yet: give it room (below), and your other devices will have it too."));
        }
        if let files::Room::Short(more) = files::room(&usage, need) {
            return Err(files::short(more, "your settings"));
        }
        usage
    };
    files::write(
        api::SETTINGS_FILE.to_string(),
        sealed,
        &usage,
        need,
        "your settings",
    )
    .await?;
    Ok(usage)
}

/// Whether what this account keeps on the chain is filled up to a bucket's
/// length (the person's setting; on until they say otherwise).
pub fn hide_length() -> bool {
    with(|core| core.settings.hide_length)
}

// ------------------------------------------------------------- sealing mail

/// `message` sealed for where it goes: WHAT IS KEPT (in this device's
/// envelope table, and sent to the account's other devices) and WHAT THE
/// CARRIER IS HANDED.
///
/// THE RULE of "Hide message length": what goes DEVICE TO DEVICE is always
/// filled up to its bucket (it costs nothing), so what is kept always is.
/// What goes BY THE MAILBOX is filled up too unless the person turned the
/// setting off: then the mailbox is handed the same message sealed again
/// with no zeros (both signed by the vault in one call). A message too
/// large for the mailbox even so only ever goes device to device.
async fn seal_for(
    keyring: &Keyring,
    to: &[Account],
    message: &Message,
) -> Result<(Vec<u8>, Vec<u8>)> {
    if hide_length() || direct::routable(to) {
        let hidden = seal_packed(keyring, to, message, true).await?;
        return Ok((hidden.clone(), hidden));
    }
    let mut both = seal_each(keyring, to, message, &[true, false]).await?;
    let (shown, hidden) = (both.pop().expect("two"), both.pop().expect("two"));
    Ok(if shown.len() > MAX_BODY {
        (hidden.clone(), hidden)
    } else {
        (hidden, shown)
    })
}

/// Whether the sealed bytes of a packed `mail` envelope say no more of its
/// length than a bucket (it was filled up, or is exactly a bucket's length
/// as it is, or is too large to be filled up at all).
pub(crate) fn hides(bytes: &[u8]) -> bool {
    match schema::open(Carrier::Parts, bytes) {
        Ok((ChatWire::Mail(sealed), _)) => {
            let inside = sealed.text.len().saturating_sub(16);
            chat_core::pad::bucket(inside) == inside
                || chat_core::pad::bucket(inside) > seal::room(sealed.slots.len())
        }
        _ => true,
    }
}

/// A message of the user's own that was sealed one way, sealed again the
/// other (to the same accounts): this device opens its own slot, which
/// asks the vault as opening any mail does. None: it is not mail this
/// account sealed.
async fn sealed_again(keyring: &Keyring, bytes: &[u8], hidden: bool) -> Result<Option<Vec<u8>>> {
    let Ok((ChatWire::Mail(sealed), _)) = schema::open(Carrier::Parts, bytes) else {
        return Ok(None);
    };
    let mine = keyring.me;
    let Ok(slot) = seal::check(
        mine.account,
        &sealed,
        &mine,
        Kind::Mail.of(schema::version_of(bytes)),
    ) else {
        return Ok(None);
    };
    let secret = keyring.secret(&slot).await?;
    let Ok(message) = seal::finish(&sealed, &slot, &secret) else {
        return Ok(None);
    };
    let to: Vec<Account> = sealed.slots.iter().map(|slot| slot.to).collect();
    seal_packed(keyring, &to, &message, hidden).await.map(Some)
}

/// `message`, sealed to the pinned keys of `to` and to the user's own
/// (the slot of its other devices), signed by the account's vault, packed.
/// `hidden`: filled up to its bucket's length.
pub(crate) async fn seal_packed(
    keyring: &Keyring,
    to: &[Account],
    message: &Message,
    hidden: bool,
) -> Result<Vec<u8>> {
    Ok(seal_each(keyring, to, message, &[hidden])
        .await?
        .pop()
        .expect("one"))
}

/// [`seal_packed`] once for each of `how`, signed by the vault together.
async fn seal_each(
    keyring: &Keyring,
    to: &[Account],
    message: &Message,
    how: &[bool],
) -> Result<Vec<Vec<u8>>> {
    let mine = keyring.me;
    let too_large = || {
        Error::new("that is too large to send: a message and its attachments are at most 256 KiB")
    };
    let mut recipients: Vec<PinnedKey> = with(|core| {
        to.iter()
            .filter(|account| **account != mine.account)
            .filter_map(|account| core.pin(*account))
            .collect()
    });
    recipients.push(mine);
    let mut made = Vec::new();
    for hidden in how {
        made.push(
            seal::seal(
                &mine,
                &recipients,
                message,
                &rand::bytes::<64>()?,
                Kind::Mail,
                *hidden,
            )
            .map_err(|error| match error {
                seal::SealError::TooLarge => too_large(),
                seal::SealError::BadKey(account) => {
                    Error::new(format!("the key of {} in Chat is not a key", name(account)))
                }
                _ => Error::new("that cannot be sealed for these recipients"),
            })?,
        );
    }
    // NEVER SEALED TO ANY OTHER KEY: every slot is for a recipient's PINNED
    // key in Chat or the user's own. A recipient with no pinned key has no
    // slot, and `send_body` does not come here for one (it holds the
    // message and knocks).
    debug_assert!(made.iter().all(|(sealed, _)| sealed
        .slots
        .iter()
        .all(|slot| slot.to == mine.account
            || with(|core| core.pin_at(slot.to, slot.version).is_some()))));
    let whats: Vec<_> = made.iter().map(|(_, what)| what.clone()).collect();
    let sigs = keyring.sign_all(&whats).await?;
    made.into_iter()
        .zip(sigs)
        .map(|((mut sealed, _), sig)| {
            sealed.sig = sig;
            schema::pack(&ChatWire::Mail(sealed)).map_err(|_| too_large())
        })
        .collect()
}

// ------------------------------------------------------------------ knocks

/// The key of the state entry that says `to` was knocked at: its value is
/// what the knock signed (`KnockSigned`, packed), which its welcome answers.
fn knock_key(to: Account) -> String {
    format!("knock/{}", name(to))
}

/// THE KNOCKS TO SEND NOW. An account that has published no key roots cannot be sealed
/// to, so what was written for it WAITS ON THIS DEVICE (`code::HELD`) and
/// the account is sent ONE thing: a `knock`, clear, signed, with no
/// content ("X wants to write to you"). One for each such account, once
/// (the state map says it was sent, on every device of this account).
/// It goes through `dock.peer` only, which the page reaches: never to the
/// chain's mailbox, which keeps sealed mail only.
pub async fn knocks_out(keyring: &Keyring) -> Result<Vec<api::PeerOut>> {
    let (me, version) = (keyring.me.account, keyring.me.version);
    let wanted: BTreeSet<Account> = with(|core| {
        core.outbox
            .values()
            .filter(|out| out.state == code::HELD)
            .flat_map(|out| out.to.iter().copied())
            .filter(|to| *to != me && core.pin(*to).is_none() && !core.flag(&knock_key(*to)))
            .collect()
    });
    let mut out = Vec::new();
    for to in wanted {
        let signed = match with(|core| core.knocking.get(&to).cloned()) {
            Some(signed) => signed,
            None => wire::KnockSigned {
                from: me,
                from_version: version,
                to,
                at_ms: pcp::now_ms(),
                nonce: rand::bytes::<16>()?,
            },
        };
        let (mut knock, what) = clear::make_knock(me, version, to, signed.at_ms, signed.nonce);
        knock.sig = keyring.sign(&what).await?;
        // (One half of the call `knock`: the welcome that answers it carries its number.)
        let id = u64::from_le_bytes(signed.nonce[..8].try_into().expect("8 bytes")).max(1);
        let Ok(bytes) = ChatWire::Knock(knock).pack_call(id) else {
            continue;
        };
        with(|core| core.knocking.insert(to, signed));
        out.push(api::PeerOut {
            to: name(to),
            instance: String::new(),
            bytes,
        });
    }
    Ok(out)
}

/// The node took the knock for `to`.
pub async fn knock_sent(keyring: &Keyring, to: Account) -> Result<()> {
    let Some(signed) = with(|core| core.knocking.remove(&to)) else {
        return Ok(());
    };
    let packed = wire::pack(&signed).map_err(|_| Error::new("a knock is fixed-size"))?;
    set_state(keyring, &knock_key(to), Some(&packed))
        .await
        .map(|_| ())
}

/// The keys in Chat of `account` at `version` of its roots, as the chain has them now.
async fn chain_pin(account: Account, version: u32) -> Result<Option<PinnedKey>> {
    Ok(chain_keys(&[account])
        .await?
        .remove(0)
        .filter(|row| row.version == version && valid_key(&row.enc) && valid_key(&row.sign)))
}

/// What arrived through `dock.peer` from `instance` of `from` (the node's
/// words, which the dock passed on). The envelope first; then:
/// - a `knock`: verified against its sender's keys as the chain has its
///   roots, it is noted ("`from` wants to write to you": there is nothing
///   else in it) and, where Chat is open for this account, answered with a
///   `welcome` to the instance that knocked;
/// - a `welcome`: verified as the answer to this account's own knock, the
///   sender's keys are pinned and what was held for that account is released;
/// - an `intro`: with the direct carrier.
pub async fn peer_in(me: Account, from: Account, instance: &str, bytes: &[u8]) -> Result<()> {
    let (message, id) = match schema::open(Carrier::Peer, bytes) {
        Ok(opened) => opened,
        Err(refused) => {
            pcp::log(&format!(
                "chat: from {} through the introducer, dropped: {refused:?}",
                name(from)
            ));
            return Ok(());
        }
    };
    // WHAT CAME BEFORE CHAT IS OPEN IS SAID NOT TO BE TAKEN (a knock apart, which needs no key): it could only be
    // dropped here, and a call's offer handed to a page the dock had just loaded behind was lost that way, in
    // silence. The page keeps what is refused like this and hands it again when Chat is open (ui/src/peer.ts).
    if !matches!(message, ChatWire::Knock(_)) {
        keyring()?;
    }
    match message {
        ChatWire::Knock(knock) => {
            let Some(sender) = chain_pin(from, knock.knock.from_version).await? else {
                return Ok(());
            };
            if let Err(error) = clear::verify_knock(&knock, from, me, &sender, pcp::now_ms()) {
                pcp::log(&format!(
                    "chat: a knock of {} was refused: {error:?}",
                    name(from)
                ));
                return Ok(());
            }
            if with(|core| core.knocks.insert(from)) {
                emit().knock(name(from));
            }
            // An account whose Chat is open says so, to the one instance that asked.
            let ready = with(|core| core.keyring.clone().filter(|_| core.me == me));
            if let (Some(keyring), Some(id)) = (ready, id) {
                let (mut welcome, what) =
                    clear::make_welcome(me, keyring.me.version, &knock, pcp::now_ms());
                welcome.sig = keyring.sign(&what).await?;
                if let Ok(bytes) = ChatWire::Welcome(welcome).pack_call(id) {
                    emit().peer_send(name(from), instance.to_string(), bytes);
                }
            }
        }
        ChatWire::Welcome(welcome) => {
            let Ok(keyring) = keyring() else {
                return Ok(());
            };
            let _guard = lock().await;
            let asked = with(|core| {
                core.knocking.get(&from).cloned().or_else(|| {
                    core.state
                        .as_ref()
                        .and_then(|state| state.get(&knock_key(from)))
                        .and_then(|value| wire::unpack::<wire::KnockSigned>(value).ok())
                })
            });
            let Some(asked) = asked else { return Ok(()) };
            let Some(sender) = chain_pin(from, welcome.welcome.from_version).await? else {
                return Ok(());
            };
            if let Err(error) = clear::verify_welcome(&welcome, &asked, &sender, pcp::now_ms()) {
                pcp::log(&format!(
                    "chat: a welcome of {} was refused: {error:?}",
                    name(from)
                ));
                return Ok(());
            }
            // WHAT THE CHAIN HAS is what is pinned (the welcome only says "look now").
            take_row(&keyring, from, &sender).await?;
            if release_held(&keyring).await? {
                want_sync();
            }
        }
        ChatWire::Intro(sealed) => {
            direct::intro_in(
                from,
                instance,
                sealed,
                Kind::Intro.of(schema::version_of(bytes)),
                bytes.len(),
                false,
            )
            .await?
        }
        // A call's signal: sealed and signed like an introduction, and nothing in it is acted on before that is checked.
        ChatWire::CallOffer(sealed) => {
            calls::signal_in(
                from,
                calls::Via::Peer(instance.to_string()),
                sealed,
                Kind::CallOffer.of(schema::version_of(bytes)),
            )
            .await?
        }
        ChatWire::CallAnswer(sealed) => {
            calls::signal_in(
                from,
                calls::Via::Peer(instance.to_string()),
                sealed,
                Kind::CallAnswer.of(schema::version_of(bytes)),
            )
            .await?
        }
        ChatWire::Call(sealed) => {
            calls::signal_in(
                from,
                calls::Via::Peer(instance.to_string()),
                sealed,
                Kind::Call.of(schema::version_of(bytes)),
            )
            .await?
        }
        // A piece of an introduction that is larger than the introducer passes at once.
        ChatWire::Part(part) => direct::peer_part(from, instance, part).await?,
        _ => {}
    }
    Ok(())
}

/// Why a held message waits, for the user.
pub fn held_note(keyless: &[Account]) -> String {
    let names: Vec<String> = keyless.iter().map(|account| name(*account)).collect();
    format!(
        "Waiting for {} to sign in. This waits on this device and is sent when they do.",
        names
            .iter()
            .map(|name| format!("@{name}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Makes `body` a message of `conv` to `to` (the OTHER accounts of the
/// conversation) and says what became of it: its id, its line's state and
/// a note. Under the lock. One of three things:
///
/// - NOBODY TO SEND IT TO (`to` is empty: a group whose only member is the
///   user, or the conversation with oneself): it is sealed to the user's
///   own key and kept in the envelope table, as every message is, and that
///   is all. No outbox row, NO TRANSACTION, no fuel. `code::SENT`.
/// - A RECIPIENT HAS PUBLISHED NO KEY ROOTS YET (it has not signed in since
///   accounts have them): nothing can be sealed to it. The message itself is kept in the outbox (`code::HELD`;
///   the row is sealed at rest) and [`release_held`] seals and sends it
///   when the key appears. The line is `code::WAITING`.
/// - Otherwise it is sealed to `to` and the user's own slot and kept in
///   the outbox and the envelope table: `code::SENDING`, which
///   `engine::flush` then carries, or `WAITING` where no carrier takes it.
pub async fn send_body(
    keyring: &Keyring,
    conv: &Id,
    body: Body,
    to: Vec<Account>,
    shown: bool,
) -> Result<(Id, u8, String, u64)> {
    let me = keyring.me.account;
    let message = Message {
        id: rand::bytes::<16>()?,
        conv: *conv,
        sent_ms: send_time(keyring, conv).await?,
        body,
    };
    // (What a receipt or a reaction says reaches the user's other devices as state, not as this envelope.)
    let for_own = !matches!(message.body, Body::Receipt(_) | Body::React(_));
    if to.is_empty() {
        if for_own {
            let bytes = seal_packed(keyring, &[], &message, true).await?;
            store::put::<store::Env>(keyring, &store::key_env(me, &message.id), &bytes).await?;
            direct::push_own(&bytes);
        }
        return Ok((message.id, code::SENT, String::new(), message.sent_ms));
    }
    let keyless = pin_missing(keyring, &to).await?;
    if !keyless.is_empty() {
        let bytes = wire::pack(&message).map_err(|_| {
            Error::new(
                "that is too large to send: a message and its attachments are at most 256 KiB",
            )
        })?;
        let out = OutRow {
            id: message.id,
            conv: *conv,
            to,
            bytes,
            state: code::HELD,
            shown,
            at_ms: message.sent_ms,
        };
        store::put::<store::Outbox>(keyring, &out.id, &store::pack(&out)).await?;
        let id = out.id;
        with(|core| core.outbox.insert(id, out));
        // The page knocks at each of them, once (`knocks_out`).
        emit().knock_wanted();
        return Ok((id, code::WAITING, held_note(&keyless), message.sent_ms));
    }
    let (kept, bytes) = seal_for(keyring, &to, &message).await?;
    let mut out = OutRow {
        id: message.id,
        conv: *conv,
        to,
        bytes,
        state: code::SENDING,
        shown,
        at_ms: message.sent_ms,
    };
    store::put::<store::Env>(keyring, &store::key_env(me, &out.id), &kept).await?;
    let (state, note) = routed(keyring, &mut out).await?;
    store::put::<store::Outbox>(keyring, &out.id, &store::pack(&out)).await?;
    if for_own {
        direct::push_own(&kept);
    }
    let id = out.id;
    with(|core| core.outbox.insert(id, out));
    Ok((id, state, note, message.sent_ms))
}

/// Asks the policy which carrier takes `out` now and does what it says:
/// the row's state (`SENDING` for the mailbox, `DIRECT` once its frames
/// are on their way over the verified channels of its recipients,
/// `WAITING` where nothing takes it), and its LINE's state and note.
///
/// WHAT GOES OVER A CHANNEL IS ALWAYS FILLED UP: a row that was sealed
/// with no zeros for the mailbox (the person's setting) and can go direct
/// now is handed over as this device kept it (the envelope table's copy,
/// which always is); with no such copy it goes by the mailbox as it is.
async fn routed(keyring: &Keyring, out: &mut OutRow) -> Result<(u8, String)> {
    let mut direct = direct::routable(&out.to);
    if direct && !hides(&out.bytes) {
        match store::get::<store::Env>(keyring, &store::key_env(keyring.me.account, &out.id))
            .await?
        {
            Some(kept) if hides(&kept) => out.bytes = kept,
            _ => direct = false,
        }
    }
    Ok(match carrier::route(out, direct) {
        Route::Mailbox => {
            out.state = code::SENDING;
            (code::SENDING, String::new())
        }
        Route::Direct => {
            out.state = code::DIRECT;
            direct::carry(out);
            (code::SENDING, String::new())
        }
        Route::Wait(why) => {
            out.state = code::WAITING;
            (code::WAITING, why)
        }
    })
}

// ------------------------------------------- held for a key that is not there

/// A held message that will not go: its line says why, and `retry` holds it again.
async fn fail_held(keyring: &Keyring, out: OutRow, why: String) -> Result<()> {
    let failed = OutRow {
        state: code::HELD_FAILED,
        ..out
    };
    store::put::<store::Outbox>(keyring, &failed.id, &store::pack(&failed)).await?;
    let (id, conv, shown) = (failed.id, failed.conv, failed.shown);
    with(|core| core.outbox.insert(id, failed));
    if shown
        && update(keyring, &conv, &id, |msg| {
            msg.state = code::FAILED;
            msg.note = why;
            true
        })
        .await?
    {
        changed(&conv);
    }
    Ok(())
}

/// THE MESSAGES HELD FOR KEY ROOTS: the chain is asked for the roots of
/// their recipients; those whose recipients all have them now are sealed
/// (with the id and the time they were written with) and become
/// `SENDING`; one that has waited [`api::HELD_MS`] fails. Whether any is
/// ready to send. Under the lock. It makes no transaction: the caller
/// flushes (a page's call) or asks a view to `sync`.
///
/// Called at start and whenever the events may have been missed
/// (`catch_up`), by `sync`, when the account answers a knock (`welcome`),
/// and when the conversation is opened.
pub async fn release_held(keyring: &Keyring) -> Result<bool> {
    let held: Vec<OutRow> = with(|core| {
        core.outbox
            .values()
            .filter(|out| out.state == code::HELD)
            .cloned()
            .collect()
    });
    if held.is_empty() || with(|core| core.my_version()) == 0 {
        return Ok(false);
    }
    let me = with(|core| core.me);
    let all: Vec<Account> = held.iter().flat_map(|out| out.to.iter().copied()).collect();
    let keyless = pin_missing(keyring, &all).await?;
    let now = pcp::now_ms();
    let mut ready = false;
    for out in held {
        let waits: Vec<Account> = out
            .to
            .iter()
            .copied()
            .filter(|account| keyless.contains(account))
            .collect();
        if !waits.is_empty() {
            if now.saturating_sub(out.at_ms) >= api::HELD_MS {
                let names: Vec<String> = waits.iter().map(|account| name(*account)).collect();
                fail_held(
                    keyring,
                    out,
                    format!(
                        "{} did not sign in in 30 days, so this was never sent",
                        names.join(", ")
                    ),
                )
                .await?;
            }
            continue;
        }
        let sealed = match wire::unpack::<Message>(&out.bytes) {
            Ok(message) => seal_for(keyring, &out.to, &message).await,
            Err(_) => Err(Error::new(
                "the message kept on this device is not what was written",
            )),
        };
        let bytes = match sealed {
            // (The vault is not to be had now: the message stays held, for the next look.)
            Err(error) if keyring::refused(&error).is_some() => return Err(error),
            Ok(both) => both,
            Err(error) => {
                fail_held(keyring, out, error.text().to_string()).await?;
                continue;
            }
        };
        let (kept, bytes) = bytes;
        let mut row = OutRow {
            bytes,
            state: code::SENDING,
            ..out
        };
        store::put::<store::Env>(keyring, &store::key_env(me, &row.id), &kept).await?;
        let (state, note) = routed(keyring, &mut row).await?;
        store::put::<store::Outbox>(keyring, &row.id, &store::pack(&row)).await?;
        direct::push_own(&kept);
        let (id, conv, shown) = (row.id, row.conv, row.shown);
        ready |= row.state == code::SENDING;
        with(|core| core.outbox.insert(id, row));
        if shown
            && update(keyring, &conv, &id, |msg| {
                msg.state = state;
                msg.note = note;
                true
            })
            .await?
        {
            changed(&conv);
        }
    }
    Ok(ready)
}

/// [`release_held`], from anything that is not itself about to flush:
/// what became ready is said to a view (`sync_wanted`).
pub async fn recheck_held() -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    if !with(|core| core.outbox.values().any(|out| out.state == code::HELD)) {
        return Ok(());
    }
    let ready = {
        let _guard = lock().await;
        release_held(&keyring).await?
    };
    if ready {
        status_changed();
        want_sync();
    }
    Ok(())
}

/// Whether something of `conv` is held for an account's key roots.
pub fn holds(conv: &Id) -> bool {
    with(|core| {
        core.outbox
            .values()
            .any(|out| out.conv == *conv && out.state == code::HELD)
    })
}

/// A line of the user's own, appended as it is sent. Under the lock.
pub async fn append_own(
    keyring: &Keyring,
    conv: &Id,
    line: Msg,
    attachments: &[Vec<u8>],
) -> Result<()> {
    // (It says a later time than now where it was raised above the newest line: `send_time`.)
    arrived(keyring, conv, &line.id, line.sent_ms).await?;
    append(keyring, conv, line, attachments, false).await
}

/// What became of a message a carrier took: its state moves, and it
/// leaves the outbox (or stays there as `failed`, for `retry`).
pub async fn carried(id: Id, how: Carried) -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    let Some(out) = with(|core| {
        core.flying.remove(&id);
        core.outbox.get(&id).cloned()
    }) else {
        return Ok(());
    };
    let moved = match how {
        Carried::Sent => {
            with(|core| core.outbox.remove(&id));
            store::erase::<store::Outbox>(&keyring, &id).await?;
            out.shown
                && update(&keyring, &out.conv, &id, |msg| {
                    let rises = msg.state == code::SENDING
                        || msg.state == code::WAITING
                        || msg.state == code::FAILED;
                    if rises {
                        msg.state = code::SENT;
                        msg.note.clear();
                    }
                    rises
                })
                .await?
        }
        Carried::Failed(why) => {
            let failed = OutRow {
                state: code::FAILED,
                ..out.clone()
            };
            store::put::<store::Outbox>(&keyring, &id, &store::pack(&failed)).await?;
            with(|core| core.outbox.insert(id, failed));
            out.shown
                && update(&keyring, &out.conv, &id, |msg| {
                    msg.state = code::FAILED;
                    msg.note = why;
                    true
                })
                .await?
        }
    };
    if moved {
        changed(&out.conv);
    }
    Ok(())
}

/// Offers what waits for a carrier again (a direct channel was verified):
/// what is `WAITING` and can go over the channels now, goes. Under the lock.
pub async fn offer_waiting(keyring: &Keyring) -> Result<()> {
    let waiting: Vec<OutRow> = with(|core| {
        core.outbox
            .values()
            .filter(|out| out.state == code::WAITING)
            .cloned()
            .collect()
    });
    for mut out in waiting {
        let (state, note) = routed(keyring, &mut out).await?;
        if out.state == code::WAITING {
            continue;
        }
        store::put::<store::Outbox>(keyring, &out.id, &store::pack(&out)).await?;
        let (id, conv, shown, mailbox) = (out.id, out.conv, out.shown, out.state == code::SENDING);
        with(|core| core.outbox.insert(id, out));
        if shown
            && update(keyring, &conv, &id, |msg| {
                msg.state = state;
                msg.note = note;
                true
            })
            .await?
        {
            changed(&conv);
        }
        if mailbox {
            want_sync();
        }
    }
    Ok(())
}

/// A DEVICE OF `account` SAID OVER A VERIFIED CHANNEL THAT IT STORED the
/// message `id` (`Ack`): the account has it. Its line moves to delivered
/// when every account it went to has it, and the message leaves the outbox
/// when nobody is left to carry it to. Under the lock.
pub async fn acked(keyring: &Keyring, id: &Id, account: Account) -> Result<()> {
    let Some(mut out) = with(|core| {
        core.outbox
            .get(id)
            .filter(|out| {
                out.to.contains(&account)
                    && out.state != code::HELD
                    && out.state != code::HELD_FAILED
            })
            .cloned()
    }) else {
        return Ok(());
    };
    out.to.retain(|to| *to != account);
    if out.to.is_empty() {
        with(|core| {
            core.outbox.remove(id);
            core.flying.remove(id);
        });
        store::erase::<store::Outbox>(keyring, id).await?;
    } else {
        store::put::<store::Outbox>(keyring, id, &store::pack(&out)).await?;
        with(|core| core.outbox.insert(*id, out.clone()));
    }
    // (The channel's `ack` is the tick: written down, so that every device of the account has it.)
    if out.shown && tick(keyring, &out.conv, id, account, false, pcp::now_ms()).await? {
        changed(&out.conv);
    }
    Ok(())
}

/// A message that went over a channel was not acknowledged in time, or its
/// channel closed: the SAME envelope goes by the mailbox to whoever did not
/// acknowledge it (a receiver that has it drops the second copy by its id);
/// one too large for the mailbox waits for a channel again. Under the lock.
pub async fn unacked(keyring: &Keyring, id: &Id) -> Result<()> {
    let Some(mut out) = with(|core| {
        core.outbox
            .get(id)
            .filter(|out| out.state == code::DIRECT)
            .cloned()
    }) else {
        return Ok(());
    };
    // WHAT WENT OVER THE CHANNEL WAS FILLED UP, as everything device to device is. Where the person turned
    // "Hide message length" off, what the mailbox keeps is the same message SEALED AGAIN with no zeros. (Where
    // the vault does not answer now, it goes as it is: longer, never less hidden.)
    if !hide_length() {
        match sealed_again(keyring, &out.bytes, false).await {
            Ok(Some(shown)) => out.bytes = shown,
            Ok(None) => {}
            Err(error) => pcp::log(&format!(
                "chat: a message goes by the mailbox filled up, as it went direct: {}",
                error.text()
            )),
        }
    }
    let (state, note) = match carrier::route(&out, false) {
        Route::Wait(why) => (code::WAITING, why),
        _ => (code::SENDING, String::new()),
    };
    out.state = state;
    store::put::<store::Outbox>(keyring, id, &store::pack(&out)).await?;
    let (conv, shown) = (out.conv, out.shown);
    with(|core| core.outbox.insert(*id, out));
    if state == code::WAITING
        && shown
        && update(keyring, &conv, id, |msg| {
            msg.state = code::WAITING;
            msg.note = note;
            true
        })
        .await?
    {
        changed(&conv);
    }
    if state == code::SENDING {
        want_sync();
    }
    Ok(())
}

/// The receipts that waited for a transaction and are owed to `account`
/// go over its channel instead, now that there is one. Under the lock.
pub async fn receipts_over(keyring: &Keyring, account: Account) -> Result<()> {
    let mine: Vec<DueRow> = with(|core| {
        let (mine, rest): (Vec<DueRow>, Vec<DueRow>) = std::mem::take(&mut core.due)
            .into_iter()
            .partition(|row| row.to == account);
        core.due = rest;
        mine
    });
    if mine.is_empty() {
        return Ok(());
    }
    save_due(keyring).await?;
    for row in mine {
        if with(|core| core.convs.get(&row.conv).is_some_and(|conv| !conv.request)) {
            owe(keyring, &row.conv, row.to, &row.delivered, &row.read).await?;
        }
    }
    Ok(())
}

// -------------------------------------------------- the work owed the chain

enum Item {
    /// An introduction by the chain's signal (the labelled fallback).
    Signal(Account, Vec<Vec<u8>>),
    Ack(Vec<u64>),
    Receipt(DueRow, Vec<u8>),
    Message(Id),
}

fn actions(item: &Item) -> Vec<(&'static str, Vec<u8>)> {
    match item {
        Item::Signal(to, parts) => parts
            .iter()
            .map(|data| ("signal", carrier::signal_args(*to, data)))
            .collect(),
        Item::Ack(ids) => vec![("ack", carrier::ack_args(ids))],
        Item::Receipt(due, body) => vec![("send", carrier::send_args(&[due.to], body))],
        Item::Message(id) => {
            with(|core| core.outbox.get(id).map(carrier::mailbox)).unwrap_or_default()
        }
    }
}

/// For how long the acknowledgements still wait ([`ACK_SETTLE_MS`]); 0: they can go.
fn acks_settle_in(core: &Core) -> u64 {
    if core.acks.is_empty() {
        return 0;
    }
    ACK_SETTLE_MS.saturating_sub(pcp::now_ms().saturating_sub(core.acks_at))
}

/// Waits until the acknowledgements that are owed can go with the next transaction.
pub async fn settle() {
    let wait = with(|core| acks_settle_in(core));
    if wait != 0 {
        let _ = host::sleep(wait as u32).await;
    }
}

/// The next batch of work, taken out of what is pending.
async fn take_work(keyring: &Keyring) -> Result<Vec<Item>> {
    let _guard = lock().await;
    let mut items = Vec::new();
    let acks: Vec<u64> = with(|core| {
        if acks_settle_in(core) != 0 {
            return Vec::new();
        }
        let n = core.acks.len().min(MAX_ACK);
        core.acks.drain(..n).collect()
    });
    if !acks.is_empty() {
        items.push(Item::Ack(acks));
    }
    let mine = keyring.me;
    let mut sends = 0;
    let mut bytes = 0;
    {
        for (to, parts) in with(|core| std::mem::take(&mut core.signals)) {
            items.push(Item::Signal(to, parts));
        }
        // A receipt for each account that is owed some, sealed now.
        let due: Vec<DueRow> = with(|core| {
            let n = core.due.len().min(MAX_SENDS / 2);
            core.due.drain(..n).collect()
        });
        if !due.is_empty() {
            save_due(keyring).await?;
        }
        // (Sealed each, then signed by the vault TOGETHER: one call for all of them.)
        let mut receipts = Vec::new();
        for row in due {
            let allowed = with(|core| core.convs.get(&row.conv).is_some_and(|conv| !conv.request));
            let Some(pin) = with(|core| core.pin(row.to)).filter(|_| allowed) else {
                continue;
            };
            let body = Body::Receipt(wire::Receipt {
                delivered: row.delivered.clone(),
                read: row.read.clone(),
            });
            let message = Message {
                id: rand::bytes::<16>()?,
                conv: row.conv,
                sent_ms: pcp::now_ms(),
                body,
            };
            // (By the mailbox: filled up or not as the person set.)
            let Ok((sealed, what)) = seal::seal(
                &mine,
                &[pin, mine],
                &message,
                &rand::bytes::<64>()?,
                Kind::Mail,
                hide_length(),
            ) else {
                continue;
            };
            receipts.push((row, sealed, what));
        }
        let whats: Vec<_> = receipts.iter().map(|(_, _, what)| what.clone()).collect();
        let signed = match keyring.sign_all(&whats).await {
            Ok(signed) => signed,
            Err(error) => {
                // (The receipts stay owed: nothing was sent.)
                for (row, _, _) in receipts {
                    with(|core| core.due.push(row));
                }
                save_due(keyring).await?;
                return Err(error);
            }
        };
        for ((row, mut sealed, _), sig) in receipts.into_iter().zip(signed) {
            sealed.sig = sig;
            let Ok(packed) = schema::pack(&ChatWire::Mail(sealed)) else {
                continue;
            };
            sends += 1;
            bytes += packed.len();
            items.push(Item::Receipt(row, packed));
        }
        // In the order they were written (several can wait at once: what was held for an account's key roots).
        let ready: Vec<(Id, usize, usize)> = with(|core| {
            let mut ready: Vec<&OutRow> = core
                .outbox
                .values()
                .filter(|out| out.state == code::SENDING && !core.flying.contains(&out.id))
                .collect();
            ready.sort_by_key(|out| out.at_ms);
            ready
                .into_iter()
                .map(|out| (out.id, carrier::mailbox(out).len(), out.bytes.len()))
                .collect()
        });
        for (id, count, size) in ready {
            if sends > 0 && (sends + count > MAX_SENDS || bytes + size * count > MAX_TX_BYTES) {
                break;
            }
            sends += count;
            bytes += size * count;
            with(|core| core.flying.insert(id));
            items.push(Item::Message(id));
        }
    }
    Ok(items)
}

async fn submit(items: &[Item]) -> Result<()> {
    let mut transaction = host::transaction();
    for item in items {
        for (method, data) in actions(item) {
            transaction.add(method, data);
        }
    }
    transaction.submit().await?;
    with(|core| core.transactions += 1);
    Ok(())
}

/// The mails of `ids` the inbox still has: one that expired, or that
/// another device acknowledged, would fail every acknowledgement it is in.
async fn still_there(ids: &[u64]) -> Result<Vec<u64>> {
    let user = with(|core| core.user.clone());
    let mut there = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_INBOX_PAGES {
        let page =
            answers::read_inbox(&ask(answers::inbox(&user, after.as_deref(), false)).await?)?;
        there.extend(
            page.mails
                .iter()
                .map(|mail| mail.id)
                .filter(|id| ids.contains(id)),
        );
        if !page.more || page.end.is_none() {
            break;
        }
        after = page.end;
    }
    Ok(there)
}

/// One item by itself was refused by the chain.
async fn refused(keyring: &Keyring, item: Item, why: &Error) -> Result<u32> {
    match item {
        Item::Ack(ids) => {
            let there = still_there(&ids).await?;
            if there.is_empty() {
                return Ok(0);
            }
            if there.len() < ids.len() && submit(&[Item::Ack(there.clone())]).await.is_ok() {
                with(|core| core.ack_tries = 0);
                return Ok(1);
            }
            // REFUSED, AND THE MAILS ARE STILL IN THE INBOX (seen on a node: an acknowledgement pushed
            // in the moment its mails arrived came back not applied). The chain's rows are not
            // forgotten: the acknowledgement stays owed, this flush stops, and a view is asked to
            // `sync` again a few times; after that it goes with whatever is done next.
            pcp::log(&format!("chat: the chain refused an acknowledgement of {} mail(s) that are still in the inbox ({}): it stays owed", there.len(), why.text()));
            let again = with(|core| {
                core.acks.splice(0..0, there);
                core.acks_at = pcp::now_ms().max(1);
                core.stalled = true;
                core.ack_tries = core.ack_tries.saturating_add(1);
                core.pending_since = pcp::now_ms().max(1);
                core.ack_tries <= ACK_TRIES
            });
            if again {
                emit().sync_wanted();
            }
        }
        // A receipt is not owed twice; an introduction that was refused is over.
        Item::Receipt(..) | Item::Signal(..) => {}
        Item::Message(id) => carried(id, Carried::Failed(why.text().to_string())).await?,
    }
    let _ = keyring;
    Ok(0)
}

/// Makes transactions of the work that is pending until none is left:
/// one for everything where the chain takes it (`ack` of up to 64 mails,
/// a `send` for each receipt and each message). Called while serving a
/// view's request only: a host signs nothing a plugin starts by itself.
/// How many transactions were applied.
pub async fn flush() -> Result<u32> {
    let Ok(keyring) = keyring() else { return Ok(0) };
    let mut made = 0;
    for _ in 0..64 {
        let items = take_work(&keyring).await?;
        if items.is_empty() {
            break;
        }
        match submit(&items).await {
            Ok(()) => {
                made += 1;
                if items.iter().any(|item| matches!(item, Item::Ack(_))) {
                    with(|core| core.ack_tries = 0);
                }
                for item in items {
                    if let Item::Message(id) = item {
                        carried(id, Carried::Sent).await?;
                    }
                }
            }
            Err(error) if error.kind() == kind::CHAIN => {
                // The chain refused the whole: each part is tried by itself, so that one bad part fails alone.
                let alone = items.len() == 1;
                for item in items {
                    if alone {
                        made += refused(&keyring, item, &error).await?;
                        continue;
                    }
                    match submit(std::slice::from_ref(&item)).await {
                        Ok(()) => {
                            made += 1;
                            if let Item::Message(id) = item {
                                carried(id, Carried::Sent).await?;
                            }
                        }
                        Err(error) if error.kind() == kind::CHAIN => {
                            made += refused(&keyring, item, &error).await?
                        }
                        Err(error) => put_back(&keyring, vec![item], &error).await?,
                    }
                }
            }
            Err(error) => {
                // Not the chain's no (no reply, no fuel, no key): the work stays owed.
                put_back(&keyring, items, &error).await?;
                with(|core| core.pending_since = 0);
                status_changed();
                return Err(error);
            }
        }
        if with(|core| std::mem::take(&mut core.stalled)) {
            break;
        }
    }
    with(|core| {
        core.pending_since = if core.pending() == 0 {
            0
        } else {
            core.pending_since
        }
    });
    if made > 0 {
        status_changed();
    }
    Ok(made)
}

async fn put_back(keyring: &Keyring, items: Vec<Item>, why: &Error) -> Result<()> {
    for item in items {
        match item {
            Item::Ack(ids) => with(|core| core.acks.extend(ids)),
            // (An introduction is of the moment: it is not tried again.)
            Item::Signal(..) => {}
            Item::Receipt(due, _) => {
                owe(keyring, &due.conv, due.to, &due.delivered, &due.read).await?
            }
            Item::Message(id) => carried(id, Carried::Failed(why.text().to_string())).await?,
        }
    }
    Ok(())
}

/// `sync`: what a view calls when it hears `sync_wanted`. Work that just
/// arrived waits a moment for more of its kind, so that several mails cost
/// one transaction.
pub async fn sync() -> Result<u32> {
    if with(|core| std::mem::replace(&mut core.syncing, true)) {
        return Ok(0);
    }
    let result = async {
        // What is held for an account's key roots is looked at again: roots that appeared while nothing was heard.
        if let Ok(keyring) = keyring() {
            if with(|core| core.outbox.values().any(|out| out.state == code::HELD)) {
                let _guard = lock().await;
                release_held(&keyring).await?;
            }
        }
        let (pending, since) = with(|core| (core.pending(), core.pending_since));
        if pending == 0 {
            return Ok(0);
        }
        let waited = pcp::now_ms().saturating_sub(since);
        if since != 0 && waited < DEBOUNCE_MS {
            let _ = host::sleep((DEBOUNCE_MS - waited) as u32).await;
        }
        settle().await;
        flush().await
    }
    .await;
    with(|core| core.syncing = false);
    result
}

// ------------------------------------------------------------- open, close

/// CHAT CLOSES on this device: what was in memory is dropped, with the
/// store key, and `status().keys` says why (`api::keys`). The sealed
/// tables stay as they are; `open` reads them again.
pub fn close(state: &'static str) {
    let changed = with(|core| {
        let changed = core.keyring.is_some() || core.keys != state;
        let (user, me, epoch, started, knocks) = (
            std::mem::take(&mut core.user),
            core.me,
            core.epoch + 1,
            core.started,
            std::mem::take(&mut core.knocks),
        );
        *core = Core {
            user,
            me,
            epoch,
            started,
            knocks,
            keys: state,
            ..Core::default()
        };
        changed
    });
    direct::forget();
    calls::forget();
    if changed {
        status_changed();
    }
}

/// OPENS CHAT FOR THE SIGNED-IN ACCOUNT ON THIS DEVICE, asking the user
/// nothing: the account's own key roots are read from the chain (the
/// platform publishes them at sign-in; Chat never does), the vault is
/// asked for the store key of this device's tables (every device of the
/// account, with the same passkey, is given the same one), and the tables
/// are read. What stands in the way is answered, in the words of
/// `api::keys`, not failed: the roots are not on the chain yet
/// (`pending`), the vault is locked, the browser keeps it apart, or it was
/// opened with another passkey than the one the roots were made with.
pub async fn open() -> Result<&'static str> {
    let user = host::user();
    let me = account(&user)?;
    if with(|core| core.keyring.is_some() && core.me == me) {
        return Ok(api::keys::READY);
    }
    let Some(mine) = chain_keys(&[me]).await?.remove(0) else {
        close(api::keys::PENDING);
        return Ok(api::keys::PENDING);
    };
    let keyring = match Keyring::open(mine).await {
        Ok(keyring) => Rc::new(keyring),
        Err(error) => match keyring::refused(&error) {
            Some(state) => {
                close(state);
                return Ok(state);
            }
            None => return Err(error),
        },
    };
    load(user, me, keyring).await?;
    Ok(api::keys::READY)
}

/// Reads this device's store under the keyring's store key into memory.
async fn load(user: String, me: Account, keyring: Rc<Keyring>) -> Result<()> {
    let _guard = lock().await;
    let chain = keyring.me.chain;

    let devices = pcp::Table::<store::Device>::new();
    let device: Id = match devices
        .get(&user)
        .await?
        .and_then(|row| Id::try_from(row.id).ok())
    {
        Some(id) => id,
        None => {
            let id = rand::bytes::<16>()?;
            devices
                .put(&store::Device {
                    user: user.clone(),
                    id: id.to_vec(),
                })
                .await?;
            id
        }
    };

    // The small tables, whole: what opens under the store key.
    let mut pins: BTreeMap<Account, Vec<PinnedKey>> = BTreeMap::new();
    for plain in store::scan::<store::Pin>(&keyring).await? {
        let row: PinRow = store::unpack(&plain)?;
        pins.entry(row.account).or_default().push(PinnedKey {
            account: row.account,
            version: row.version,
            enc: row.enc,
            sign: row.sign,
            chain,
        });
    }
    // The user's own keys at this version of its roots: what verifies its own group operations.
    let mine = keyring.me;
    let new = {
        let all = pins.entry(me).or_default();
        let new = !all.iter().any(|pin| pin.version == mine.version);
        if new {
            all.push(mine);
        }
        new
    };
    if new {
        let pin = PinRow {
            account: me,
            version: mine.version,
            enc: mine.enc,
            sign: mine.sign,
        };
        store::put::<store::Pin>(
            &keyring,
            &store::key_pin(me, mine.version),
            &store::pack(&pin),
        )
        .await?;
    }
    for all in pins.values_mut() {
        all.sort_by_key(|pin| pin.version);
    }
    let mut logs: BTreeMap<Id, Vec<OpRow>> = BTreeMap::new();
    for plain in store::scan::<store::Ops>(&keyring).await? {
        let row: OpRow = store::unpack(&plain)?;
        logs.entry(row.conv).or_default().push(row);
    }
    let mut groups = BTreeMap::new();
    for (id, mut log) in logs {
        log.sort_by_key(|row| row.seq);
        let mut group = Group::new(id);
        for row in &log {
            let key = |account: Account, version: u32| {
                pins.get(&account)
                    .and_then(|all| all.iter().find(|pin| pin.version == version))
                    .copied()
            };
            if group.apply(&row.op, key).is_err() {
                pcp::log(
                    "chat: a kept group operation does not apply any more; the log ends before it",
                );
                break;
            }
        }
        groups.insert(id, group);
    }
    let mut pictures = BTreeSet::new();
    for plain in store::scan::<store::Pic>(&keyring).await? {
        let row: PicRow = store::unpack(&plain)?;
        pictures.insert((row.conv, row.hash));
    }
    let mut convs = BTreeMap::new();
    for plain in store::scan::<store::Conv>(&keyring).await? {
        let row: ConvRow = store::unpack(&plain)?;
        convs.insert(row.id, row);
    }
    let mut state = StateMap::new(device);
    for plain in store::scan::<store::State>(&keyring).await? {
        state.merge(&[store::unpack::<StateRow>(&plain)?.entry]);
    }
    let mut held: Vec<HeldRow> = Vec::new();
    for plain in store::scan::<store::Held>(&keyring).await? {
        held.push(store::unpack(&plain)?);
    }
    held.sort_by_key(|row| row.at_ms);
    let mut outbox = BTreeMap::new();
    for plain in store::scan::<store::Outbox>(&keyring).await? {
        let row: OutRow = store::unpack(&plain)?;
        outbox.insert(row.id, row);
    }
    let due = match store::get::<store::Meta>(&keyring, store::META_DUE).await? {
        Some(plain) => store::unpack::<DueRows>(&plain)?.rows,
        None => Vec::new(),
    };

    // THE PERSON'S SETTINGS: what this device last had, then the one sealed file in the account's Files, which
    // every device of the account reads: the newer holds. (Files is asked nothing it must decide; where it
    // cannot be read, what the device has holds, and with nothing at all the default does: hidden.)
    let mut kept = match store::get::<store::Meta>(&keyring, store::META_SETTINGS).await? {
        Some(plain) => store::unpack::<store::SettingsFile>(&plain).unwrap_or_default(),
        None => store::SettingsFile::default(),
    };
    if let Some(file) = settings_in_files(&keyring).await {
        if file.at_ms > kept.at_ms {
            store::put::<store::Meta>(&keyring, store::META_SETTINGS, &store::pack(&file)).await?;
            kept = file;
        }
    }
    let (settings, settings_at) = (kept.settings, kept.at_ms);

    direct::forget();
    calls::forget();
    with(|core| {
        let (epoch, started, knocks) = (
            core.epoch + 1,
            core.started,
            std::mem::take(&mut core.knocks),
        );
        *core = Core {
            user,
            me,
            keyring: Some(keyring.clone()),
            keys: api::keys::READY,
            epoch,
            started,
            knocks,
            device,
            pins,
            groups,
            pictures,
            convs,
            state: Some(state),
            held: held.into(),
            outbox,
            due,
            settings,
            settings_at,
            ..Core::default()
        };
        if core.pending() != 0 {
            core.note_pending();
        }
    });
    Ok(())
}

/// At start, and whenever the events may have been missed: the pinned keys
/// are compared with the chain's rows, and the inbox is read to its end, a
/// page at a time (following `hasNextPage`, not the number of rows).
pub async fn catch_up() -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let (epoch, user, me) = with(|core| (core.epoch, core.user.clone(), core.me));
    let current = || with(|core| core.epoch == epoch && core.keyring.is_some());
    // THE ACCOUNT'S OWN ROOTS FIRST: if they are not the ones Chat was opened under any more (the account was
    // recovered with another passkey, elsewhere), what this device holds is of keys nobody seals to. Chat is
    // opened again under the chain's: the vault says whether this device's passkey is theirs.
    if let Some(mine) = chain_keys(&[me])
        .await?
        .remove(0)
        .filter(|mine| *mine != keyring.me)
    {
        match Keyring::open(mine).await {
            Ok(keyring) => load(user, me, Rc::new(keyring)).await?,
            Err(error) => close(keyring::refused(&error).unwrap_or(api::keys::NONE)),
        }
        status_changed();
        return Ok(());
    }
    {
        let _guard = lock().await;
        let pinned: Vec<Account> = with(|core| {
            core.pins
                .keys()
                .copied()
                .filter(|account| *account != me)
                .collect()
        });
        let rows = chain_keys(&pinned).await?;
        for (account, row) in pinned.iter().zip(&rows) {
            if let Some(row) = row {
                take_row(&keyring, *account, row).await?;
            }
        }
        // And what is held for an account's key roots: it may have signed in meanwhile.
        release_held(&keyring).await?;
    }
    let mut after: Option<String> = None;
    for _ in 0..MAX_INBOX_PAGES {
        if !current() {
            return Ok(());
        }
        let page = answers::read_inbox(&ask(answers::inbox(&user, after.as_deref(), true)).await?)?;
        // (The vault is asked ONCE for the whole page.)
        let secrets = ahead(
            &keyring,
            &page
                .mails
                .iter()
                .map(|mail| &mail.body[..])
                .collect::<Vec<_>>(),
        )
        .await?;
        for mail in &page.mails {
            if !current() {
                return Ok(());
            }
            process_with(Some(mail.id), &mail.body, &secrets).await;
        }
        if !page.more || page.end.is_none() {
            break;
        }
        after = page.end;
    }
    if with(|core| core.pending()) != 0 {
        want_sync();
    }
    Ok(())
}

// ------------------------------------------------------- the live events

/// One of the service's live events, as a subscriber is sent it.
pub async fn on_event(body: &[u8]) -> Result<()> {
    use chat_wire::events::Event;
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return Ok(());
    };
    if service != account(api::SERVICE)? {
        return Ok(());
    }
    if keyring().is_err() {
        return Ok(());
    }
    let (me, user) = with(|core| (core.me, core.user.clone()));
    match Event::unpack(index, data) {
        Some(Event::Mail(mail)) => {
            // Small: whole in the event. Larger: fetched by its id.
            let body = if mail.body.is_empty() && mail.size != 0 {
                match answers::read_mail(&ask(answers::mail(&user, mail.id)).await?)? {
                    Some(row) => row.body,
                    // Gone already (acknowledged elsewhere, or expired).
                    None => return Ok(()),
                }
            } else {
                mail.body
            };
            process(Some(mail.id), &body).await;
        }
        Some(Event::Acked(acked)) if acked.account == me => {
            // Another device of the account acknowledged them.
            with(|core| core.acks.retain(|id| !acked.ids.contains(id)));
        }
        // THE FALLBACK INTRODUCER: an introduction (or a part of one) as a signalling event.
        Some(Event::Signal(signal)) => direct::signal_in(signal.from, &signal.data).await?,
        _ => {}
    }
    Ok(())
}

/// Follows the service's events for as long as the instance lives.
pub async fn follow() -> Result<()> {
    let mut first = true;
    loop {
        let mut heard = false;
        let mut updates = host::subscribe(answers::PULSE);
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            if !heard && !first {
                // Events may have passed while nothing was subscribed.
                pcp::spawn(catch_up());
            }
            heard = true;
            for body in &update.events {
                if let Err(error) = on_event(body).await {
                    pcp::log(&format!("chat: an event was not applied: {error}"));
                }
            }
        }
        first = false;
        if !heard {
            let _ = host::sleep(2_000).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::pin;

    /// What a future gives when it never has to wait.
    fn at_once<F: Future>(future: F) -> F::Output {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("it waited"),
        }
    }

    /// A page the dock loaded behind is handed what the dock held the moment
    /// it says it is here, before Chat is open. Dropping it in silence lost a
    /// call's offer: it is refused, in words the page reads ("not open"), and
    /// the page hands it again when Chat is open (ui/src/peer.ts).
    #[test]
    fn what_comes_through_the_introducer_before_chat_is_open_is_refused_and_not_dropped() {
        assert!(
            keyring().is_err(),
            "Chat is open in a test that never opened it"
        );
        let part = schema::pack(&ChatWire::Part(wire::Part {
            id: [7; 16],
            index: 0,
            count: 2,
            bytes: vec![1, 2, 3],
        }))
        .unwrap();
        let refused = at_once(peer_in(1, 2, "0123456789abcdef", &part))
            .expect_err("a piece of a call's offer was taken (dropped) while Chat is not open");
        assert!(
            format!("{refused:?}").to_lowercase().contains("not open"),
            "{refused:?}"
        );
    }

    /// What is not a message of Chat at all is dropped as before: there is nothing to keep.
    #[test]
    fn what_is_no_message_of_chat_is_dropped_whether_or_not_chat_is_open() {
        assert!(at_once(peer_in(1, 2, "0123456789abcdef", &[0xff; 8])).is_ok());
    }
}
