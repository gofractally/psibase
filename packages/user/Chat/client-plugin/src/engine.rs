//! The engine: what the plugin holds in memory while it is unlocked, the
//! receive pipeline, the send pipeline, and the work it owes the chain.
//!
//! MEMORY IS THE TRUTH for what is small and needed at once (the pinned
//! keys, the conversations' heads, the groups, the state map, the outbox):
//! it is read whole from the sealed tables at `unlock` and every change is
//! written through. Messages, attachments and envelopes are only in their
//! tables and are read when asked for.
//!
//! ONE THING AT A TIME. Tasks interleave at every `await`, so everything
//! that changes the store runs under [`lock`]: a view's command and the
//! handling of one incoming envelope never mix. The lock is not held while
//! a transaction is signed, during a pause, or while another app's plugin
//! is asked.

use crate::answers::{self, KeyRow, Known};
use crate::carrier::{self, Carried, Route};
use crate::direct;
use crate::rand;
use crate::store::{
    self, code, AttMeta, ChunkRow, ConvRow, DueRow, DueRows, HeldRow, Msg, OpRow, OutRow, PicRow,
    PinRow, Reacted, StateRow, CHUNK,
};
use chat_client_api::{self as api, events};
use chat_core::clear;
use chat_core::group::{self, Applied, Group, GroupError};
use chat_core::keys::{valid_key, Key};
use chat_core::label::Label;
use chat_core::order;
use chat_core::receive::{receive, Lookup, Membership, Received, Reject};
use chat_core::schema::{self, Carrier, ChatWire, Messages};
use chat_core::seal::{self, OpenError};
use chat_core::state::{self, StateMap};
use chat_core::wire::{
    self, Account, Body, GroupOps, GroupPicture, Message, PictureRef, Sealed, SignedOp, What,
};
use chat_core::{conv, Id, Identity, PinnedKey};
use chat_wire::limits::MAX_ACK;
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, host, kind, Error, Notify, Result};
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
/// left out of a transaction; `sync`, which nobody waits for, waits until they are not.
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
    pub identity: Option<Rc<Identity>>,
    /// The account whose seed was opened here last (`unlock`), by its
    /// number. It stays when the seed is dropped because another account
    /// signed in ([`drop_anothers`]): that account is refused until it
    /// opens its own ([`mine`]). None: no seed was opened yet.
    pub owned: Option<Account>,
    /// Raised at every `unlock`: a task of an earlier one stops.
    pub epoch: u64,
    /// The chain's key row for the user: version, enc, sign.
    pub chain_row: Option<(u32, Vec<u8>, Vec<u8>)>,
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
    /// THE MAILS OF THE INBOX THAT WERE HANDLED HERE: each one's id, and the digest of its bytes
    /// ([`handled_mark`]). A mail stays in the inbox until its acknowledgement lands. Met again meanwhile
    /// (`catch_up` reads the inbox from its first page), it is known by these BEFORE it is opened, and is
    /// not opened again ([`process`]). By its bytes too: the ids are a counter of the service's, so after
    /// a fork an id may be another mail's, which must be opened. An id is let go of when the chain says
    /// its mail was acknowledged, or when a whole read of the inbox no longer shows it.
    handled: BTreeMap<u64, [u8; 32]>,
    /// When the newest of them was noted (ms): see [`ACK_SETTLE_MS`].
    acks_at: u64,
    pub due: Vec<DueRow>,
    /// READ RECEIPTS THAT WAIT FOR THE USER'S OWN WORD in their conversation ([`owe_read`]): reading says
    /// nothing to anybody by itself. No transaction is made for them and none carries them until the user
    /// sends something there ([`release_reads`]), so they are no pending work.
    pub reads: Vec<DueRow>,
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
    /// write to you"), each with the account it knocked AT (that one
    /// first): kept in memory only, so that an account with no chat key,
    /// which has no store here yet, is told too. An account is told its
    /// own ([`knocks_of_me`]).
    pub knocks: BTreeSet<(Account, Account)>,
    /// The knocks made and not yet said to be sent: what each signed.
    knocking: BTreeMap<Account, wire::KnockSigned>,
    /// THE CHAIN-SIGNAL FALLBACK of the introducer: introductions that
    /// wait for a transaction (`chat::signal`), each for one account, as
    /// one or more events' data.
    pub signals: Vec<(Account, Vec<Vec<u8>>)>,
    /// THE BADGE'S MEMORY ([`crate::badge`]): of each conversation that
    /// holds something for the person, the line its notice is about, as
    /// it was last looked up (none: it has no such line). A conversation
    /// that changed since is not in it.
    pub noticed: BTreeMap<Id, Option<crate::badge::Line>>,
    /// The two lists of conversations in their order, for a live query's
    /// page ([`crate::query::Lists`]).
    pub lists: crate::query::Lists,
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
    pub fn my_keys(&self) -> Option<(Key, Key)> {
        self.identity
            .as_ref()
            .map(|identity| (identity.public().enc, identity.public().sign))
    }
    /// The chain's row holds exactly this seed's keys.
    pub fn published(&self) -> bool {
        match (&self.chain_row, self.my_keys()) {
            (Some((_, enc, sign)), Some((my_enc, my_sign))) => {
                enc[..] == my_enc[..] && sign[..] == my_sign[..]
            }
            _ => false,
        }
    }
    pub fn mismatch(&self) -> bool {
        self.identity.is_some() && self.chain_row.is_some() && !self.published()
    }
    pub fn my_version(&self) -> u32 {
        if self.published() {
            self.chain_row.as_ref().map_or(0, |row| row.0)
        } else {
            0
        }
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

pub fn identity() -> Result<Rc<Identity>> {
    with(|core| core.identity.clone())
        .ok_or_else(|| Error::new("locked: the chat seed has not been opened on this device yet"))
}

impl Core {
    /// The seed that was opened here last is ANOTHER account's than the
    /// one signed in (the two by their numbers).
    pub fn anothers(&self) -> bool {
        self.owned.is_some_and(|owner| owner != self.me)
    }
}

/// THE CHECK OF EVERY METHOD THAT ANSWERS OR CHANGES AN ACCOUNT'S CHAT DATA:
/// what this plugin holds, or held last, is the signed-in account's to ask
/// for. Where the seed that was opened here last is another account's
/// ([`Core::anothers`]) it fails with `locked`: that account is told
/// nothing and changes nothing, until it opens its own seed. Where no seed
/// was opened, or the account's own was, it passes, and the method says
/// what it always said.
pub fn mine() -> Result<()> {
    if with(|core| core.anothers()) {
        return Err(Error::new(api::LOCKED));
    }
    Ok(())
}

/// AN ACCOUNT WAS SIGNED IN (`login`; the plugin's memory says who).
/// THE PLUGIN'S OWN GUARD: no host signs a second account into a live
/// instance today (one user per instance), and nothing here leans on that.
/// Where the seed that is open is ANOTHER account's, IT IS DROPPED, at
/// this first moment the plugin knows of it: the identity and everything
/// that was opened under it leave memory, so that what runs with no
/// method called (an event's mail, the held mails, the catch-up, the
/// flush) finds no seed, and nothing is sent or taken in that account's
/// name while another is signed in. What the device keeps stays, sealed:
/// the account opens its seed again as at a first use. Whose seed it was
/// stays too ([`Core::owned`]), and so do the knocks, which are no
/// seed's. Nothing is said.
pub fn drop_anothers() {
    if !with(|core| core.anothers()) {
        return;
    }
    direct::forget();
    with(|core| {
        *core = Core {
            user: std::mem::take(&mut core.user),
            me: core.me,
            owned: core.owned,
            epoch: core.epoch,
            started: core.started,
            knocks: std::mem::take(&mut core.knocks),
            ..Core::default()
        };
    });
}

/// The accounts that knocked at the signed-in account since this plugin
/// started.
pub fn knocks_of_me(say: crate::Words) -> Vec<String> {
    with(|core| {
        core.knocks
            .iter()
            .filter(|(at, _)| *at == core.me)
            .map(|(_, from)| say(*from))
            .collect()
    })
}

pub(crate) fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

pub fn changed(conv: &Id) {
    emit().changed(hex(conv));
    // (Whatever a view reads again, the badge may be another for.)
    crate::badge::touched(conv);
    // (And an open query's answer.)
    crate::live::touched(conv);
}

pub fn status_changed() {
    emit().status();
    crate::live::say();
}

/// The work that waits for a transaction now (`Core::pending`); none:
/// there is no memory to ask (the thread is ending).
pub(crate) fn waiting_now() -> Option<u32> {
    CORE.try_with(|core| core.borrow().pending()).ok()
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
        // (Whoever held it is done: what waits for a transaction may be another count.)
        crate::live::settled();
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

/// The chain's key rows of these accounts, in the order asked.
pub async fn chain_keys(accounts: &[Account]) -> Result<Vec<Option<KeyRow>>> {
    let mut rows = Vec::with_capacity(accounts.len());
    for some in accounts.chunks(answers::MAX_KEYS) {
        let names: Vec<String> = some.iter().map(|account| name(*account)).collect();
        rows.extend(answers::read_keys(&ask(answers::keys_of(&names)).await?)?);
    }
    if rows.len() != accounts.len() {
        return Err(Error::new(
            "the chat service's answer: not the keys that were asked for",
        ));
    }
    Ok(rows)
}

// -------------------------------------------------------------------- pins

/// What became of a key row that was offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinned {
    /// Pinned: the account's first.
    First,
    /// What is pinned already.
    Same,
    /// A later version: pinned, and its conversations say so.
    Raised,
    /// A lower version than the pinned one, other keys for a pinned
    /// version, or no keys at all: not taken.
    Refused,
}

/// Takes a row of the key directory for an account: pins it on first use,
/// follows a later version (the account's conversations are then
/// `safety_changed`), and REFUSES a lower one. Under the lock.
pub async fn take_key(
    identity: &Identity,
    account: Account,
    version: u32,
    enc: &[u8],
    sign: &[u8],
) -> Result<Pinned> {
    let (Ok(enc), Ok(sign)) = (Key::try_from(enc), Key::try_from(sign)) else {
        return Ok(Pinned::Refused);
    };
    if version == 0 || !valid_key(&enc) || !valid_key(&sign) {
        return Ok(Pinned::Refused);
    }
    let pin = PinnedKey {
        account,
        version,
        enc,
        sign,
    };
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
            let row = PinRow { account, version, enc, sign };
            store::put::<store::Pin>(identity, &store::key_pin(account, version), &store::pack(&row)).await?;
            if outcome == Pinned::Raised && account != with(|core| core.me) {
                safety_changed(identity, account).await?;
            }
        }
        Pinned::Refused => pcp::log(&format!("chat: a key row of {} at version {version} was refused (a lower version, or other keys for a pinned one)", name(account))),
        Pinned::Same => {}
    }
    Ok(outcome)
}

pub(crate) async fn take_row(
    identity: &Identity,
    account: Account,
    row: &KeyRow,
) -> Result<Pinned> {
    take_key(identity, account, row.version, &row.enc_key, &row.sign_key).await
}

/// Every conversation with `account` says its safety info changed, until
/// the user acknowledges it.
async fn safety_changed(identity: &Identity, account: Account) -> Result<()> {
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
        append(identity, &id, line, &[], false).await?;
        changed(&id);
    }
    Ok(())
}

/// Pins the keys of accounts that have none pinned, from the chain.
/// Answers those that still have none: accounts with no chat key (yet).
pub async fn pin_missing(identity: &Identity, accounts: &[Account]) -> Result<Vec<Account>> {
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
            take_row(identity, *account, row).await?;
        }
    }
    Ok(with(|core| {
        missing
            .into_iter()
            .filter(|account| core.pin(*account).is_none())
            .collect()
    }))
}

/// For a group's members: every one must have a chat key now. (A message
/// to one account that has none is HELD, [`send_body`]; a group's log and
/// what is said in it are not: a member who can open nothing would be
/// counted as one, so it is added after it has opened Chat.)
pub async fn ensure_pins(identity: &Identity, accounts: &[Account]) -> Result<()> {
    match pin_missing(identity, accounts).await?.first() {
        Some(account) => Err(Error::new(format!(
            "{} has no chat key yet: an account can be added to a group after it has opened Chat",
            name(*account)
        ))),
        None => Ok(()),
    }
}

/// What the chain says of these names: whether each is an account, and its key row.
pub async fn chain_accounts(accounts: &[Account]) -> Result<Vec<Known>> {
    let mut rows = Vec::with_capacity(accounts.len());
    for some in accounts.chunks(answers::MAX_KEYS) {
        let names: Vec<String> = some.iter().map(|account| name(*account)).collect();
        rows.extend(answers::read_accounts(
            &ask(answers::accounts_of(&names)).await?,
        )?);
    }
    if rows.len() != accounts.len() {
        return Err(Error::new(
            "the chat service's answer: not the accounts that were asked for",
        ));
    }
    Ok(rows)
}

/// For `open_dm`: `account` must be an account of the network. Its keys
/// are pinned now if it has any; it need not have. Under the lock.
pub async fn must_exist(identity: &Identity, account: Account) -> Result<()> {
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
        take_row(identity, account, &row).await?;
    }
    Ok(())
}

// ----------------------------------------------------------- conversations

pub async fn save_conv(identity: &Identity, id: &Id) -> Result<()> {
    match with(|core| core.convs.get(id).cloned()) {
        Some(row) => store::put::<store::Conv>(identity, id, &store::pack(&row)).await,
        None => store::erase::<store::Conv>(identity, id).await,
    }
}

pub async fn read_chunk(identity: &Identity, conv: &Id, n: u32) -> Result<ChunkRow> {
    match store::get::<store::Chunk>(identity, &store::key_chunk(conv, n)).await? {
        Some(plain) => store::unpack(&plain),
        None => Ok(ChunkRow::default()),
    }
}

async fn write_chunk(identity: &Identity, conv: &Id, n: u32, chunk: &ChunkRow) -> Result<()> {
    store::put::<store::Chunk>(identity, &store::key_chunk(conv, n), &store::pack(chunk)).await
}

/// A message's number in its conversation.
pub async fn loc(identity: &Identity, conv: &Id, id: &Id) -> Result<Option<u32>> {
    Ok(
        store::get::<store::Loc>(identity, &store::key_loc(conv, id))
            .await?
            .and_then(|plain| plain.try_into().ok())
            .map(u32::from_le_bytes),
    )
}

pub async fn find(identity: &Identity, conv: &Id, id: &Id) -> Result<Option<Msg>> {
    let Some(seq) = loc(identity, conv, id).await? else {
        return Ok(None);
    };
    Ok(read_chunk(identity, conv, seq / CHUNK)
        .await?
        .messages
        .into_iter()
        .nth((seq % CHUNK) as usize)
        .filter(|msg| msg.id == *id))
}

/// Changes a stored message. False: it is not here, or `change` left it as it was.
pub async fn update(
    identity: &Identity,
    conv: &Id,
    id: &Id,
    change: impl FnOnce(&mut Msg) -> bool,
) -> Result<bool> {
    let Some(seq) = loc(identity, conv, id).await? else {
        return Ok(false);
    };
    let mut chunk = read_chunk(identity, conv, seq / CHUNK).await?;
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
    write_chunk(identity, conv, seq / CHUNK, &chunk).await?;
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
async fn line_at(identity: &Identity, conv: &Id, seq: u32) -> Result<Option<Msg>> {
    Ok(read_chunk(identity, conv, seq / CHUNK)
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
async fn send_time(identity: &Identity, conv: &Id) -> Result<u64> {
    let count = with(|core| core.convs.get(conv).map_or(0, |row| row.count));
    let newest = if count == 0 {
        0
    } else {
        read_chunk(identity, conv, (count - 1) / CHUNK)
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
    identity: &Identity,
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
        let mut messages = read_chunk(identity, conv, n).await?.messages;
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
            identity,
            &store::key_attach(conv, &msg.id, index as u32),
            bytes,
        )
        .await?;
    }
    store::put::<store::Loc>(identity, &store::key_loc(conv, &msg.id), &seq.to_le_bytes()).await?;
    for (moved, held) in after.iter().enumerate() {
        store::put::<store::Loc>(
            identity,
            &store::key_loc(conv, &held.id),
            &(seq + 1 + moved as u32).to_le_bytes(),
        )
        .await?;
    }
    // (The last line the list shows is the last text or missed call: this one, unless one comes after it.)
    let last = !after
        .iter()
        .any(|held| !held.deleted && (held.kind == code::TEXT || held.kind == code::MISSED));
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
                code::MISSED if last => {
                    row.last_text = "Missed call".to_string();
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
            identity,
            conv,
            seq / CHUNK + index as u32,
            &ChunkRow {
                messages: part.to_vec(),
            },
        )
        .await?;
    }
    save_conv(identity, conv).await
}

/// Takes a line out of its conversation (the lines after it move down by
/// one); what is kept by its id (attachments, its envelope) stays. The line.
async fn take_out(identity: &Identity, conv: &Id, id: &Id) -> Result<Option<Msg>> {
    let (Some(seq), Some(count)) = (
        loc(identity, conv, id).await?,
        with(|core| core.convs.get(conv).map(|row| row.count)),
    ) else {
        return Ok(None);
    };
    let first = seq / CHUNK;
    let mut all: Vec<Msg> = Vec::new();
    for n in first..count.div_ceil(CHUNK) {
        all.extend(read_chunk(identity, conv, n).await?.messages);
    }
    let at = (seq % CHUNK) as usize;
    if all.get(at).map(|msg| msg.id) != Some(*id) {
        return Ok(None);
    }
    let msg = all.remove(at);
    for (index, part) in all.chunks(CHUNK as usize).enumerate() {
        write_chunk(
            identity,
            conv,
            first + index as u32,
            &ChunkRow {
                messages: part.to_vec(),
            },
        )
        .await?;
    }
    if (count - 1) % CHUNK == 0 {
        store::erase::<store::Chunk>(identity, &store::key_chunk(conv, (count - 1) / CHUNK))
            .await?;
    }
    for (index, held) in all.iter().enumerate().skip(at) {
        store::put::<store::Loc>(
            identity,
            &store::key_loc(conv, &held.id),
            &(first * CHUNK + index as u32).to_le_bytes(),
        )
        .await?;
    }
    store::erase::<store::Loc>(identity, &store::key_loc(conv, id)).await?;
    with(|core| {
        if let Some(row) = core.convs.get_mut(conv) {
            row.count = count - 1;
            if seq < row.read {
                row.read -= 1;
            }
        }
    });
    save_conv(identity, conv).await?;
    Ok(Some(msg))
}

/// A line's place changed (another device of the account received it
/// earlier: `at/`): if it no longer stands between its neighbours, it is
/// taken out and put in again where it belongs. Whether it moved.
async fn put_again(identity: &Identity, conv: &Id, id: &Id) -> Result<bool> {
    let (Some(seq), Some(count)) = (
        loc(identity, conv, id).await?,
        with(|core| core.convs.get(conv).map(|row| row.count)),
    ) else {
        return Ok(false);
    };
    let Some(msg) = line_at(identity, conv, seq)
        .await?
        .filter(|msg| msg.id == *id)
    else {
        return Ok(false);
    };
    let here = with(|core| place_of(core, conv, &msg));
    let below = if seq > 0 {
        line_at(identity, conv, seq - 1).await?
    } else {
        None
    };
    let above = if seq + 1 < count {
        line_at(identity, conv, seq + 1).await?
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
    let Some(msg) = take_out(identity, conv, id).await? else {
        return Ok(false);
    };
    append(identity, conv, msg, &[], false).await?;
    Ok(true)
}

/// A LINE ARRIVES AT THE ACCOUNT NOW (somebody's, or one made here): if it
/// says a later time than now, now is written down as its time, once for
/// every device of the account (`chat_core::order`: nobody's clock puts a
/// line in the future).
async fn arrived(identity: &Identity, conv: &Id, id: &Id, sent_ms: u64) -> Result<()> {
    if let Some(now) = order::clamp(sent_ms, pcp::now_ms()) {
        // (Never a moment before the newest line here stands at: this device's clock may have been set back.)
        let moment = now.max(with(|core| {
            core.convs.get(conv).map_or(0, |row| row.last_at_ms)
        }));
        set_state(identity, &at_key(conv, id), Some(&moment.to_le_bytes())).await?;
    }
    Ok(())
}

/// The conversation of the user and `peer`, made if there is none. Whether it is a request.
pub async fn ensure_dm(identity: &Identity, peer: Account, by_me: bool) -> Result<bool> {
    let (id, request, made) = with(|core| {
        let id = conv::dm(core.me, peer);
        if let Some(row) = core.convs.get(&id) {
            return (id, row.request, false);
        }
        let request = !by_me && !core.known(peer);
        core.convs.insert(
            id,
            // (No title: a conversation of two is called by the other account when an answer is made,
            // `title_of`.)
            ConvRow {
                id,
                peer,
                request,
                ..ConvRow::default()
            },
        );
        (id, request, true)
    });
    if made {
        save_conv(identity, &id).await?;
    }
    Ok(request)
}

// ------------------------------------------------------------------- state

/// Sets (or, with none, deletes) an entry of the state map and keeps it.
/// WHETHER THE MAP CHANGED: false where what was held holds (an earlier
/// time of a key whose earliest holds, a later saying of a reaction), and
/// then nothing is written and nothing is sent.
pub async fn set_state(identity: &Identity, key: &str, value: Option<&[u8]>) -> Result<bool> {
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
    store::put::<store::State>(identity, key.as_bytes(), &store::pack(&StateRow { entry })).await?;
    Ok(true)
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
pub(crate) const UNREAD_WINDOW: u32 = 512;

/// A conversation's unread count, counted again from what was read on any
/// device: the messages of others (among the newest [`UNREAD_WINDOW`])
/// that have no `seen/` entry.
async fn recount_unread(identity: &Identity, conv: &Id) -> Result<()> {
    let Some((count, me)) = with(|core| core.convs.get(conv).map(|row| (row.count, core.me)))
    else {
        return Ok(());
    };
    let mut unread = 0;
    let mut chunk = (u32::MAX, ChunkRow::default());
    for seq in count.saturating_sub(UNREAD_WINDOW)..count {
        if chunk.0 != seq / CHUNK {
            chunk = (seq / CHUNK, read_chunk(identity, conv, seq / CHUNK).await?);
        }
        if let Some(msg) = chunk.1.messages.get((seq % CHUNK) as usize) {
            let counts = msg.from != me
                && !msg.deleted
                && (msg.kind == code::TEXT || msg.kind == code::MISSED);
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
        save_conv(identity, conv).await?;
    }
    Ok(())
}

/// STATE ENTRIES FROM ANOTHER DEVICE OF THE ACCOUNT (a verified channel
/// between two devices that hold the same keys): merged into the map, kept,
/// and what each means is done here too: a message deleted there is deleted
/// here, a request accepted there is accepted here, a conversation declined
/// there goes here, what was read there is read here. Under the lock.
pub async fn merge_state(identity: &Identity, entries: &[wire::Entry]) -> Result<()> {
    let changed_entries =
        with(|core| core.state.as_mut().map(|state| state.merge(entries))).unwrap_or_default();
    let mut touched: BTreeSet<Id> = BTreeSet::new();
    let mut recount: BTreeSet<Id> = BTreeSet::new();
    for entry in changed_entries {
        store::put::<store::State>(
            identity,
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
                    erase_message(identity, &conv, &id).await?;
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
                    save_conv(identity, &conv).await?;
                }
            }
            "block" if !entry.deleted => forget_conv(identity, &conv).await?,
            "safety" if !entry.deleted => {
                if with(|core| {
                    core.convs
                        .get_mut(&conv)
                        .map(|row| std::mem::replace(&mut row.safety, false))
                }) == Some(true)
                {
                    save_conv(identity, &conv).await?;
                }
            }
            "seen" => {
                recount.insert(conv);
            }
            // A TICK under a message of mine, learned on another device of mine: it is under it here too.
            "got" | "readby" if !entry.deleted => {
                if let Some((id, by, _)) = parts_of(&entry.key) {
                    let me = with(|core| core.me);
                    update(identity, &conv, &id, |msg| {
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
                    update(identity, &conv, &id, |msg| {
                        react_in(msg, by, emoji, said.on)
                    })
                    .await?;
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
                    put_again(identity, &conv, &id).await?;
                }
            }
            _ => {}
        }
        touched.insert(conv);
    }
    for conv in &recount {
        recount_unread(identity, conv).await?;
    }
    for conv in touched {
        changed(&conv);
    }
    Ok(())
}

/// Nothing of a message stays on this device but its place and that it
/// was seen (it was deleted for me, here or on another device of mine).
/// Whether it was here.
pub async fn erase_message(identity: &Identity, conv: &Id, id: &Id) -> Result<bool> {
    let Some(msg) = find(identity, conv, id).await? else {
        return Ok(false);
    };
    if msg.deleted {
        return Ok(true);
    }
    for index in 0..msg.attachments.len() {
        store::erase::<store::Attach>(identity, &store::key_attach(conv, id, index as u32)).await?;
    }
    update(identity, conv, id, |msg| {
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
    store::put::<store::Env>(identity, &store::key_env(msg.from, id), &[]).await?;
    if with(|core| core.outbox.remove(id).is_some()) {
        store::erase::<store::Outbox>(identity, id).await?;
    }
    let count = with(|core| core.convs.get(conv).map_or(0, |row| row.count));
    if loc(identity, conv, id).await? == Some(count.saturating_sub(1)) {
        with(|core| core.convs.get_mut(conv).map(|row| row.last_text.clear()));
        save_conv(identity, conv).await?;
    }
    Ok(true)
}

/// Everything of a conversation on this device goes (its request was
/// declined, here or on another device of mine).
pub async fn forget_conv(identity: &Identity, conv: &Id) -> Result<()> {
    let Some(row) = with(|core| core.convs.get(conv).cloned()) else {
        return Ok(());
    };
    for n in 0..row.count.div_ceil(CHUNK) {
        for msg in read_chunk(identity, conv, n).await?.messages {
            for index in 0..msg.attachments.len() {
                store::erase::<store::Attach>(
                    identity,
                    &store::key_attach(conv, &msg.id, index as u32),
                )
                .await?;
            }
            store::erase::<store::Loc>(identity, &store::key_loc(conv, &msg.id)).await?;
            store::put::<store::Env>(identity, &store::key_env(msg.from, &msg.id), &[]).await?;
        }
        store::erase::<store::Chunk>(identity, &store::key_chunk(conv, n)).await?;
    }
    forget_pictures(identity, conv).await?;
    with(|core| {
        core.convs.remove(conv);
        core.due.retain(|due| due.conv != *conv);
        core.reads.retain(|due| due.conv != *conv);
    });
    save_due(identity).await?;
    save_reads(identity).await?;
    save_conv(identity, conv).await
}

pub async fn save_due(identity: &Identity) -> Result<()> {
    let rows = with(|core| DueRows {
        rows: core.due.clone(),
    });
    store::put::<store::Meta>(identity, store::META_DUE, &store::pack(&rows)).await
}

/// Notes receipts owed to `to` for messages of `conv`.
pub async fn owe(
    identity: &Identity,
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
            send_body(identity, conv, body, vec![to], false).await?;
        }
        return Ok(());
    }
    with(|core| note_due(&mut core.due, conv, to, delivered, read));
    save_due(identity).await
}

/// Adds receipts for `to` about messages of `conv` to `rows`: one row for each (conversation, account).
fn note_due(rows: &mut Vec<DueRow>, conv: &Id, to: Account, delivered: &[Id], read: &[Id]) {
    let at = match rows
        .iter()
        .position(|row| row.conv == *conv && row.to == to)
    {
        Some(at) => at,
        None => {
            rows.push(DueRow {
                conv: *conv,
                to,
                ..DueRow::default()
            });
            rows.len() - 1
        }
    };
    let row = &mut rows[at];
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
}

async fn save_reads(identity: &Identity) -> Result<()> {
    let rows = with(|core| DueRows {
        rows: core.reads.clone(),
    });
    store::put::<store::Meta>(identity, store::META_READS, &store::pack(&rows)).await
}

/// THE USER READ the messages `read` of `to` in `conv`. NOTHING IS SENT FOR IT, over no carrier: a page
/// shows a conversation because its address says so, which is no press of the user's, and another app can
/// open that address. The receipts are kept on the device until the user sends something in that
/// conversation ([`release_reads`]). Under the lock.
pub async fn owe_read(identity: &Identity, conv: &Id, to: Account, read: &[Id]) -> Result<()> {
    if read.is_empty() {
        return Ok(());
    }
    with(|core| note_due(&mut core.reads, conv, to, &[], read));
    save_reads(identity).await
}

/// THE USER SENDS SOMETHING IN `conv`: the read receipts that waited for that ([`owe_read`]) are owed now,
/// once: they go with what is being sent (over the channel that is open to their account, or in the
/// transaction the command makes). Under the lock.
pub async fn release_reads(identity: &Identity, conv: &Id) -> Result<()> {
    let mine: Vec<DueRow> = with(|core| {
        let (mine, rest): (Vec<DueRow>, Vec<DueRow>) = std::mem::take(&mut core.reads)
            .into_iter()
            .partition(|row| row.conv == *conv);
        core.reads = rest;
        mine
    });
    if mine.is_empty() {
        return Ok(());
    }
    save_reads(identity).await?;
    if with(|core| core.convs.get(conv).is_none_or(|row| row.request)) {
        return Ok(());
    }
    for row in mine {
        owe(identity, conv, row.to, &[], &row.read).await?;
    }
    Ok(())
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
    fn sign_key(&self, account: Account, version: u32) -> Option<Key> {
        self.core.pin_at(account, version).map(|pin| pin.sign)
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

/// What a handled mail's bytes are known by ([`Core::handled`]).
fn handled_mark(bytes: &[u8]) -> [u8; 32] {
    chat_core::keys::digest(Label::Handled, bytes)
}

/// One envelope that came by the chain's mailbox: `mail` is its id in the
/// inbox (none: it is not there, a call handed it in). It is placed, and
/// its acknowledgement is owed whatever became of it. A MAIL OF THE INBOX
/// THAT WAS HANDLED HERE ALREADY (its id, with these bytes) is not placed
/// again: nothing of it is opened and no row is read for it. Its
/// acknowledgement is owed as before.
pub async fn process(mail: Option<u64>, bytes: &[u8]) {
    let Ok(identity) = identity() else { return };
    let guard = lock().await;
    let mark = mail.map(|id| (id, handled_mark(bytes)));
    let known =
        mark.is_some_and(|(id, digest)| with(|core| core.handled.get(&id) == Some(&digest)));
    // (None: it was placed before, and is not placed again.)
    let placed = if known {
        Ok(None)
    } else {
        place(&identity, bytes, Carrier::Mailbox).await.map(Some)
    };
    match placed {
        Ok(placed) => {
            if let Some(Placed::Dropped(why)) = placed {
                pcp::log(&format!("chat: an envelope was dropped: {why}"));
            }
            if let Some((id, digest)) = mark {
                with(|core| {
                    core.handled.insert(id, digest);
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

fn version_of_my_slot(core: &Core, sealed: &Sealed) -> u32 {
    // The keys are the seed's whatever number the chain's row has: the
    // slot is opened as the version it was wrapped for.
    sealed
        .slots
        .iter()
        .find(|slot| slot.to == core.me)
        .map_or(core.my_version(), |slot| slot.version)
}

pub(crate) fn rules(identity: &Identity, sealed: &Sealed) -> Received {
    with(|core| {
        let look = Look {
            core,
            from: sealed.from,
            from_version: sealed.from_version,
        };
        receive(
            identity,
            core.me,
            version_of_my_slot(core, sealed),
            sealed,
            &look,
        )
    })
}

/// Runs the receive rules on one envelope of Chat's message schema that
/// came by `carrier` and holds mail, and applies what they accept. Under
/// the lock. THE ENVELOPE FIRST (`schema::open`): Chat's own, a type of
/// the schema that rides this carrier, sealed exactly where declared, and
/// no call's half where things are kept. Anything else is dropped: a bare
/// packed `Sealed`, which is what the mailbox carried before the schema,
/// is not an envelope and is dropped (and acknowledged) like any other.
pub async fn place(identity: &Identity, bytes: &[u8], carrier: Carrier) -> Result<Placed> {
    Ok(place_from(identity, bytes, carrier, Source::Mailbox)
        .await?
        .0)
}

/// [`place`], saying where the envelope came from. Also the id of the
/// message it holds, where its sender's signature verified and it opened
/// (what a channel's `Ack` names).
pub async fn place_from(
    identity: &Identity,
    bytes: &[u8],
    carrier: Carrier,
    source: Source,
) -> Result<(Placed, Option<Id>)> {
    let mut id = None;
    let placed = place_inner(identity, bytes, carrier, source, &mut id).await?;
    Ok((placed, id))
}

async fn place_inner(
    identity: &Identity,
    bytes: &[u8],
    carrier: Carrier,
    source: Source,
    accepted: &mut Option<Id>,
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
    if sealed.suite != wire::SUITE_P256 {
        return Ok(Placed::Dropped("a suite this build does not have"));
    }
    let from = sealed.from;
    let me = with(|core| core.me);
    if matches!(source, Source::Peer(account) if account != from) {
        return Ok(Placed::Dropped(
            "over a channel, mail that the account at its other end did not seal",
        ));
    }
    if with(|core| core.pin(from).is_none()) {
        // First use: the chain's row is pinned.
        match chain_keys(&[from]).await?.remove(0) {
            Some(row) => {
                take_row(identity, from, &row).await?;
            }
            None => return Ok(Placed::Dropped("its sender has no chat key")),
        }
    }
    let mut again = true;
    let message = loop {
        match rules(identity, &sealed) {
            Received::Accepted(message) => break message,
            Received::Duplicate => return Ok(Placed::Dropped(COPY)),
            Received::Rejected(Reject::Open(OpenError::WrongKeyVersion)) if again => {
                // Not the version pinned: the sender's row is read again.
                again = false;
                if let Some(row) = chain_keys(&[from]).await?.remove(0) {
                    take_row(identity, from, &row).await?;
                }
            }
            Received::Rejected(Reject::NotMember | Reject::UnknownConversation) if again => {
                // It may bring a group's log whose authors have no key
                // pinned here yet: theirs are pinned, and it is tried again.
                again = false;
                let sender = with(|core| {
                    Look {
                        core,
                        from,
                        from_version: sealed.from_version,
                    }
                    .pin(from)
                });
                let opened = sender.and_then(|sender| {
                    with(|core| {
                        seal::open(
                            identity,
                            me,
                            version_of_my_slot(core, &sealed),
                            &sealed,
                            &sender,
                        )
                        .ok()
                    })
                });
                match opened {
                    Some(Message {
                        body: Body::Group(ops),
                        ..
                    }) => pin_authors(identity, &ops.ops).await?,
                    Some(Message {
                        body: Body::Picture(picture),
                        ..
                    }) => pin_authors(identity, std::slice::from_ref(&picture.op)).await?,
                    _ => {}
                }
            }
            Received::Rejected(Reject::NotMember | Reject::UnknownConversation) => {
                hold(identity, bytes).await?;
                return Ok(Placed::Held);
            }
            Received::Rejected(reject) => {
                return Ok(Placed::Dropped(match reject {
                    Reject::Open(OpenError::BadSignature) => {
                        "its signature does not verify under the sender's pinned key"
                    }
                    Reject::Open(OpenError::WrongKeyVersion) => {
                        "it names a key version of its sender that is not pinned"
                    }
                    Reject::Open(OpenError::NotForMe)
                    | Reject::Open(OpenError::WrongSlotVersion) => {
                        "it has no slot for this account"
                    }
                    Reject::Open(_) => "it does not open",
                    Reject::WrongConversation => "it is not of the conversation with its sender",
                    _ => "it is not something its sender may send here",
                }))
            }
        }
    };

    *accepted = Some(message.id);
    let env = store::key_env(from, &message.id);
    if store::get::<store::Env>(identity, &env).await?.is_some() {
        return Ok(Placed::Dropped(COPY));
    }
    let conv = message.conv;
    if with(|core| core.flag(&state_key("block", &conv))) {
        store::put::<store::Env>(identity, &env, &[]).await?;
        return Ok(Placed::Dropped("its conversation was declined"));
    }
    if with(|core| core.flag(&del_key(&conv, &message.id))) {
        store::put::<store::Env>(identity, &env, &[]).await?;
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
                ensure_dm(identity, peer, from == me).await?;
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
            incoming_text(identity, from, &message, text, source, to).await?;
            true
        }
        Body::Missed(missed) => {
            if !is_group {
                let Some(peer) = peer else {
                    return Ok(Placed::Dropped("it is of no conversation here"));
                };
                ensure_dm(identity, peer, from == me).await?;
            }
            let note = if missed.video { "video" } else { "voice" }.to_string();
            if source != Source::Own {
                arrived(identity, &conv, &message.id, message.sent_ms).await?;
            }
            let line = Msg {
                id: message.id,
                from,
                sent_ms: message.sent_ms,
                kind: code::MISSED,
                state: code::SENT,
                note,
                ..Msg::default()
            };
            let unread = from != me && !with(|core| core.flag(&seen_key(&conv, &message.id)));
            append(identity, &conv, line, &[], unread).await?;
            changed(&conv);
            true
        }
        Body::React(said) => {
            if said.emoji.is_empty() {
                return Ok(Placed::Dropped("a reaction with no emoji"));
            }
            // (When its author said it: by the author's clock, and never later than now.)
            if react(
                identity,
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
                    any |= tick(identity, &conv, id, from, read, at).await?;
                }
            }
            if any {
                changed(&conv);
            }
            false
        }
        Body::Group(GroupOps { ops }) => {
            return placed_ops(
                identity,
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
                identity,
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
    store::put::<store::Env>(identity, &env, if keep { bytes } else { &[] }).await?;
    Ok(Placed::Stored)
}

/// Membership operations that an accepted envelope brought, and with a
/// `Body::Picture` the bytes its one operation names.
#[allow(clippy::too_many_arguments)]
async fn placed_ops(
    identity: &Identity,
    conv: &Id,
    from: Account,
    here: bool,
    ops: &[SignedOp],
    picture: Option<&Vec<u8>>,
    env: &[u8],
    bytes: &[u8],
) -> Result<Placed> {
    let done = apply_ops(identity, conv, from, here, ops).await?;
    if done.gap {
        // Operations before these are missing here.
        hold(identity, bytes).await?;
        return Ok(Placed::Held);
    }
    store::put::<store::Env>(identity, env, bytes).await?;
    if let (Some(picture), [op]) = (picture, ops) {
        take_picture(identity, conv, op, picture).await?;
    }
    if !done.redo.is_empty() {
        reissue(identity, conv, done.redo).await?;
    }
    if done.any {
        retry_held(identity).await?;
    }
    Ok(Placed::Stored)
}

/// THE BYTES OF A GROUP'S PICTURE ARE KEPT ONLY WHERE A SIGNED OPERATION
/// NAMES THEM: `op` must be in the group's log here (it applied, now or
/// before, as every operation does: its author a member, its signature
/// under the author's pinned key) and `bytes` must have the SHA-256 and the
/// size it says. Anything else is dropped, and the group shows its
/// generated picture until the right bytes come.
async fn take_picture(identity: &Identity, conv: &Id, op: &SignedOp, bytes: &[u8]) -> Result<()> {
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
    keep_picture(identity, conv, named, bytes).await?;
    changed(conv);
    Ok(())
}

/// Keeps a picture's bytes (the caller has checked that `named` names them).
pub async fn keep_picture(
    identity: &Identity,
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
        identity,
        &store::key_pic(conv, &named.hash),
        &store::pack(&row),
    )
    .await?;
    with(|core| core.pictures.insert((*conv, named.hash)));
    Ok(())
}

/// The bytes of a picture of the group that are on this device.
pub async fn picture_bytes(
    identity: &Identity,
    conv: &Id,
    hash: &[u8; 32],
) -> Result<Option<PicRow>> {
    match store::get::<store::Pic>(identity, &store::key_pic(conv, hash)).await? {
        Some(plain) => Ok(Some(store::unpack(&plain)?)),
        None => Ok(None),
    }
}

/// Everything of a group's pictures on this device goes (its request was declined).
pub async fn forget_pictures(identity: &Identity, conv: &Id) -> Result<()> {
    let held: Vec<[u8; 32]> = with(|core| {
        core.pictures
            .iter()
            .filter(|held| held.0 == *conv)
            .map(|held| held.1)
            .collect()
    });
    for hash in held {
        store::erase::<store::Pic>(identity, &store::key_pic(conv, &hash)).await?;
        with(|core| core.pictures.remove(&(*conv, hash)));
    }
    Ok(())
}

async fn incoming_text(
    identity: &Identity,
    from: Account,
    message: &Message,
    text: &wire::Text,
    source: Source,
    to: Vec<Account>,
) -> Result<()> {
    let conv = message.conv;
    if loc(identity, &conv, &message.id).await?.is_some() {
        return Ok(());
    }
    let me = with(|core| core.me);
    let reply_preview = match &text.reply_to {
        Some(target) => find(identity, &conv, target)
            .await?
            .filter(|msg| !msg.deleted)
            .map(|msg| preview(&msg.text)),
        None => None,
    };
    if source != Source::Own {
        arrived(identity, &conv, &message.id, message.sent_ms).await?;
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
    append(identity, &conv, line, &bytes, unread).await?;
    // A receipt is never sent for a conversation that is still a request. NOR FOR WHAT A CHANNEL BROUGHT: the
    // channel's own `Ack` says it is stored here, and what another device of mine brought it has answered for.
    if source == Source::Mailbox
        && from != me
        && !with(|core| core.convs.get(&conv).is_none_or(|row| row.request))
    {
        owe(identity, &conv, from, &[message.id], &[]).await?;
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
    identity: &Identity,
    conv: &Id,
    id: &Id,
    account: Account,
    read: bool,
    at_ms: u64,
) -> Result<bool> {
    let me = with(|core| core.me);
    if find(identity, conv, id)
        .await?
        .is_some_and(|msg| msg.from != me || !msg.to.contains(&account))
    {
        return Ok(false);
    }
    if !set_state(
        identity,
        &tick_key(conv, id, account, read),
        Some(&at_ms.to_le_bytes()),
    )
    .await?
    {
        return Ok(false);
    }
    update(identity, conv, id, |msg| receipt_in(msg, me, account, read)).await
}

/// A REACTION as `by` said it at `at_ms`: written to the account's state,
/// where what its author said LAST holds (so one that was put and taken
/// back is taken back whichever was heard first, on every device), and
/// done to the message here if this is the last said. Whether the line
/// changed. Under the lock.
pub async fn react(
    identity: &Identity,
    conv: &Id,
    target: &Id,
    by: Account,
    emoji: &str,
    on: bool,
    at_ms: u64,
) -> Result<bool> {
    let value = wire::pack(&wire::Reacted { at_ms, on })
        .map_err(|_| Error::new("a reaction is fixed-size"))?;
    if !set_state(identity, &react_key(conv, target, by, emoji), Some(&value)).await? {
        return Ok(false);
    }
    update(identity, conv, target, |msg| react_in(msg, by, emoji, on)).await
}

/// A reaction of the user's own, now: later than anything a device of the
/// account wrote down for it before (a device whose clock ran ahead).
pub async fn react_mine(
    identity: &Identity,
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
    react(identity, conv, target, me, emoji, on, at).await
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
/// none pinned here. One with no chat key is passed over.
async fn pin_authors(identity: &Identity, ops: &[SignedOp]) -> Result<()> {
    let missing: Vec<Account> = with(|core| {
        accounts_of(ops)
            .into_iter()
            .filter(|account| core.pin(*account).is_none())
            .collect()
    });
    let rows = chain_keys(&missing).await?;
    for (account, row) in missing.iter().zip(&rows) {
        if let Some(row) = row {
            take_row(identity, *account, row).await?;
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
    identity: &Identity,
    conv: &Id,
    from: Account,
    here: bool,
    ops: &[SignedOp],
) -> Result<OpsDone> {
    pin_authors(identity, ops).await?;
    let me = with(|core| core.me);
    let mut group =
        with(|core| core.groups.get(conv).cloned()).unwrap_or_else(|| Group::new(*conv));
    let old_len = group.log().len();
    let mut done = OpsDone::default();
    let mut first: Option<usize> = None;
    let mut lines = Vec::new();
    for op in ops {
        let applied = with(|core| {
            group.apply(op, |account, version| {
                core.pin_at(account, version).map(|pin| pin.sign)
            })
        });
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
            identity,
            &store::key_ops(conv, seq as u32),
            &store::pack(&row),
        )
        .await?;
    }
    for seq in log.len()..old_len {
        store::erase::<store::Ops>(identity, &store::key_ops(conv, seq as u32)).await?;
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
    save_conv(identity, conv).await?;
    for op in &lines {
        let (note, text) = op_line(op);
        let mut id = [0u8; 16];
        id.copy_from_slice(&group::op_hash(op)[..16]);
        if loc(identity, conv, &id).await?.is_none() {
            if here {
                arrived(identity, conv, &id, op.op.at_ms).await?;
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
            append(identity, conv, line, &[], false).await?;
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
pub async fn author(identity: &Identity, conv: &Id, what: What) -> Result<()> {
    let (me, version, group) =
        with(|core| (core.me, core.my_version(), core.groups.get(conv).cloned()));
    let group = group.unwrap_or_else(|| Group::new(*conv));
    if version == 0 {
        return Err(Error::new("publish your chat keys first"));
    }
    let before = group.members().to_vec();
    // (Its line stands at this time: after the operation before it, as the log has them.)
    let at_ms = send_time(identity, conv).await?;
    let op = group.make_op(identity, me, version, at_ms, what);
    // The same check every receiver makes, before anything is kept.
    let key = identity.public().sign;
    let mut after = group.clone();
    match after.apply(&op, |account, at| {
        (account == me && at == version).then_some(key)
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
    // Nobody is added, and nothing is sent, unless every recipient has a chat key.
    ensure_pins(identity, &[&added[..], &others[..]].concat()).await?;
    // A PICTURE GOES WITH ITS BYTES, which the caller kept before authoring (`keep_picture`).
    let body = match &op.op.what {
        What::Picture(named) if !named.is_none() => {
            let row = picture_bytes(identity, conv, &named.hash)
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
    apply_ops(identity, conv, me, true, std::slice::from_ref(&op)).await?;
    // (A group of the user alone: the operation is kept here and there is nobody to send it to.)
    if !others.is_empty() {
        send_body(identity, conv, body, others, false).await?;
    }
    if !added.is_empty() {
        for part in after.log().chunks(wire::MAX_OPS) {
            send_body(
                identity,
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
            if let Some(row) = picture_bytes(identity, conv, &hash).await? {
                send_body(
                    identity,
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

/// What an operation that was issued again is known by, while this instance
/// lives: SHA-256 of the conversation's id and then the packed operation,
/// with no label.
fn reissue_mark(conv: &Id, what: &What) -> [u8; 32] {
    chat_core::keys::sha256(&[&conv[..], &psio::to_pssz(what)[..]].concat())
}

/// Operations of the user's own that a fork dropped are issued again, once.
async fn reissue(identity: &Identity, conv: &Id, redo: Vec<What>) -> Result<()> {
    for what in redo {
        let mark = reissue_mark(conv, &what);
        if !with(|core| core.reissued.insert(mark)) {
            continue;
        }
        if let Err(error) = author(identity, conv, what).await {
            pcp::log(&format!(
                "chat: an operation that lost a fork was not issued again: {error}"
            ));
        }
    }
    Ok(())
}

// -------------------------------------------------------------------- held

async fn hold(identity: &Identity, bytes: &[u8]) -> Result<()> {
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
        store::erase::<store::Held>(identity, &store::key_held(&evicted.bytes)).await?;
    }
    let row = HeldRow {
        at_ms: pcp::now_ms(),
        bytes: bytes.to_vec(),
    };
    store::put::<store::Held>(identity, &store::key_held(bytes), &store::pack(&row)).await
}

/// A group's operations arrived: what was held is tried again, each once.
fn retry_held<'a>(identity: &'a Identity) -> Pin<Box<dyn Future<Output = Result<()>> + 'a>> {
    Box::pin(async move {
        let held: Vec<HeldRow> = with(|core| core.held.drain(..).collect());
        for row in held {
            store::erase::<store::Held>(identity, &store::key_held(&row.bytes)).await?;
            // (One that still has no place is held again by `place`.)
            if let Err(error) = place(identity, &row.bytes, Carrier::Mailbox).await {
                pcp::log(&format!(
                    "chat: a held envelope could not be placed: {error}"
                ));
            }
        }
        Ok(())
    })
}

// ----------------------------------------------------------------- sending

/// `message`, sealed to the pinned keys of `to` and to the user's own
/// (the slot of its other devices), packed.
pub(crate) fn seal_packed(
    identity: &Identity,
    to: &[Account],
    message: &Message,
) -> Result<Vec<u8>> {
    let (me, version) = with(|core| (core.me, core.my_version()));
    let too_large = || {
        Error::new("that is too large to send: a message and its attachments are at most 256 KiB")
    };
    let mut recipients: Vec<PinnedKey> = with(|core| {
        to.iter()
            .filter(|account| **account != me)
            .filter_map(|account| core.pin(*account))
            .collect()
    });
    recipients.push(identity.pinned(me, version));
    let sealed = seal::seal(
        identity,
        me,
        version,
        &recipients,
        message,
        &rand::bytes::<64>()?,
    )
    .map_err(|error| match error {
        seal::SealError::TooLarge => too_large(),
        seal::SealError::BadKey(account) => {
            Error::new(format!("the chat key of {} is not a key", name(account)))
        }
        _ => Error::new("that cannot be sealed for these recipients"),
    })?;
    // NEVER SEALED TO ANY OTHER KEY: every slot is for a recipient's PINNED
    // chat key or the user's own. A recipient with no pinned key has no
    // slot, and `send_body` does not come here for one (it holds the
    // message and knocks).
    debug_assert!(sealed
        .slots
        .iter()
        .all(|slot| slot.to == me || with(|core| core.pin_at(slot.to, slot.version).is_some())));
    schema::pack(&ChatWire::Mail(sealed)).map_err(|_| too_large())
}

// ------------------------------------------------------------------ knocks

/// The key of the state entry that says `to` was knocked at: its value is
/// what the knock signed (`KnockSigned`, packed), which its welcome answers.
fn knock_key(to: Account) -> String {
    format!("knock/{}", name(to))
}

/// THE KNOCKS TO SEND NOW. An account with no chat key cannot be sealed
/// to, so what was written for it WAITS ON THIS DEVICE (`code::HELD`) and
/// the account is sent ONE thing: a `knock`, clear, signed, with no
/// content ("X wants to write to you"). One for each such account, once
/// (the state map says it was sent, on every device of this account).
/// It goes through `dock.peer` only, which the page reaches: never to the
/// chain's mailbox, which keeps sealed mail only.
pub async fn knocks_out(identity: &Identity) -> Result<Vec<api::PeerOut>> {
    let (me, version) = with(|core| (core.me, core.my_version()));
    if version == 0 {
        return Ok(Vec::new());
    }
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
        let knock = clear::make_knock(identity, me, version, to, signed.at_ms, signed.nonce);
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
pub async fn knock_sent(identity: &Identity, to: Account) -> Result<()> {
    let Some(signed) = with(|core| core.knocking.remove(&to)) else {
        return Ok(());
    };
    let packed = wire::pack(&signed).map_err(|_| Error::new("a knock is fixed-size"))?;
    set_state(identity, &knock_key(to), Some(&packed))
        .await
        .map(|_| ())
}

/// The key row of `account` at `version`, as the chain has it now.
async fn chain_pin(account: Account, version: u32) -> Result<Option<PinnedKey>> {
    let Some(row) = chain_keys(&[account]).await?.remove(0) else {
        return Ok(None);
    };
    let (Ok(enc), Ok(sign)) = (
        Key::try_from(&row.enc_key[..]),
        Key::try_from(&row.sign_key[..]),
    ) else {
        return Ok(None);
    };
    Ok(
        (row.version == version && valid_key(&enc) && valid_key(&sign)).then_some(PinnedKey {
            account,
            version,
            enc,
            sign,
        }),
    )
}

/// What arrived through `dock.peer` from `instance` of `from` (the node's
/// words, which the dock passed on). The envelope first; then:
/// - a `knock`: verified against its sender's key row on the chain, it is
///   noted ("`from` wants to write to you": there is nothing else in it)
///   and, where this account HAS a chat key, answered with a `welcome` to
///   the instance that knocked;
/// - a `welcome`: verified as the answer to this account's own knock, the
///   chain's row is pinned and what was held for that account is released;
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
            if with(|core| core.knocks.insert((me, from))) {
                emit().knock(name(from));
                crate::live::say();
            }
            // An account that has a key says so, to the one instance that asked.
            let ready = with(|core| {
                core.identity
                    .clone()
                    .filter(|_| core.me == me && core.my_version() > 0)
                    .map(|identity| (identity, core.my_version()))
            });
            if let (Some((identity, version)), Some(id)) = (ready, id) {
                let welcome = clear::make_welcome(&identity, me, version, &knock, pcp::now_ms());
                if let Ok(bytes) = ChatWire::Welcome(welcome).pack_call(id) {
                    emit().peer_send(name(from), instance.to_string(), bytes);
                }
            }
        }
        ChatWire::Welcome(welcome) => {
            let Ok(identity) = identity() else {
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
            // THE CHAIN'S ROW is what is pinned (the welcome only says "look now").
            take_key(&identity, from, sender.version, &sender.enc, &sender.sign).await?;
            if release_held(&identity).await? {
                want_sync();
            }
        }
        ChatWire::Intro(sealed) => {
            direct::intro_in(from, instance, sealed, bytes.len(), false).await?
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
    format!("{} has not opened Chat yet. This waits on this device and is sent the first time they open Chat.", names.join(", "))
}

/// Makes `body` a message of `conv` to `to` (the OTHER accounts of the
/// conversation) and says what became of it: its id, its line's state and
/// a note. Under the lock. One of three things:
///
/// - NOBODY TO SEND IT TO (`to` is empty: a group whose only member is the
///   user, or the conversation with oneself): it is sealed to the user's
///   own key and kept in the envelope table, as every message is, and that
///   is all. No outbox row, NO TRANSACTION, no fuel. `code::SENT`.
/// - A RECIPIENT HAS NO CHAT KEY YET (it never opened Chat): nothing can be
///   sealed to it. The message itself is kept in the outbox (`code::HELD`;
///   the row is sealed at rest) and [`release_held`] seals and sends it
///   when the key appears. The line is `code::WAITING`.
/// - Otherwise it is sealed to `to` and the user's own slot and kept in
///   the outbox and the envelope table: `code::SENDING`, which
///   `engine::flush` then carries, or `WAITING` where no carrier takes it.
pub async fn send_body(
    identity: &Identity,
    conv: &Id,
    body: Body,
    to: Vec<Account>,
    shown: bool,
) -> Result<(Id, u8, String, u64)> {
    let (me, version) = with(|core| (core.me, core.my_version()));
    if version == 0 {
        return Err(Error::new("publish your chat keys first"));
    }
    let message = Message {
        id: rand::bytes::<16>()?,
        conv: *conv,
        sent_ms: send_time(identity, conv).await?,
        body,
    };
    // (What a receipt or a reaction says reaches the user's other devices as state, not as this envelope.)
    let for_own = !matches!(message.body, Body::Receipt(_) | Body::React(_));
    if to.is_empty() {
        if for_own {
            let bytes = seal_packed(identity, &[], &message)?;
            store::put::<store::Env>(identity, &store::key_env(me, &message.id), &bytes).await?;
            direct::push_own(&bytes);
        }
        return Ok((message.id, code::SENT, String::new(), message.sent_ms));
    }
    let keyless = pin_missing(identity, &to).await?;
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
        store::put::<store::Outbox>(identity, &out.id, &store::pack(&out)).await?;
        let id = out.id;
        with(|core| core.outbox.insert(id, out));
        // The page knocks at each of them, once (`knocks_out`).
        emit().knock_wanted();
        return Ok((id, code::WAITING, held_note(&keyless), message.sent_ms));
    }
    let bytes = seal_packed(identity, &to, &message)?;
    let mut out = OutRow {
        id: message.id,
        conv: *conv,
        to,
        bytes,
        state: code::SENDING,
        shown,
        at_ms: message.sent_ms,
    };
    let (state, note) = routed(&mut out);
    store::put::<store::Env>(identity, &store::key_env(me, &out.id), &out.bytes).await?;
    store::put::<store::Outbox>(identity, &out.id, &store::pack(&out)).await?;
    if for_own {
        direct::push_own(&out.bytes);
    }
    let id = out.id;
    with(|core| core.outbox.insert(id, out));
    Ok((id, state, note, message.sent_ms))
}

/// Asks the policy which carrier takes `out` now and does what it says:
/// the row's state (`SENDING` for the mailbox, `DIRECT` once its frames
/// are on their way over the verified channels of its recipients,
/// `WAITING` where nothing takes it), and its LINE's state and note.
fn routed(out: &mut OutRow) -> (u8, String) {
    match carrier::route(out, direct::routable(&out.to)) {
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
    }
}

// ------------------------------------------- held for a key that is not there

/// Whether a message is held for `account`'s first chat key.
fn held_for(core: &Core, account: Account) -> bool {
    core.outbox
        .values()
        .any(|out| out.state == code::HELD && out.to.contains(&account))
}

/// A held message that will not go: its line says why, and `retry` holds it again.
async fn fail_held(identity: &Identity, out: OutRow, why: String) -> Result<()> {
    let failed = OutRow {
        state: code::HELD_FAILED,
        ..out
    };
    store::put::<store::Outbox>(identity, &failed.id, &store::pack(&failed)).await?;
    let (id, conv, shown) = (failed.id, failed.conv, failed.shown);
    with(|core| core.outbox.insert(id, failed));
    if shown
        && update(identity, &conv, &id, |msg| {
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

/// THE MESSAGES HELD FOR A CHAT KEY: the chain is asked for the keys of
/// their recipients; those whose recipients all have one now are sealed
/// (with the id and the time they were written with) and become
/// `SENDING`; one that has waited [`api::HELD_MS`] fails. Whether any is
/// ready to send. Under the lock. It makes no transaction: the caller
/// flushes (a page's call) or asks a view to `sync`.
///
/// Called at start and whenever the events may have been missed
/// (`catch_up`), by `sync`, when the chain says an account's keys changed
/// (`KeysChanged`), and when the conversation is opened.
pub async fn release_held(identity: &Identity) -> Result<bool> {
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
    let keyless = pin_missing(identity, &all).await?;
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
                    identity,
                    out,
                    format!(
                        "{} did not open Chat in 30 days, so this was never sent",
                        names.join(", ")
                    ),
                )
                .await?;
            }
            continue;
        }
        let sealed = wire::unpack::<Message>(&out.bytes)
            .map_err(|_| Error::new("the message kept on this device is not what was written"))
            .and_then(|message| seal_packed(identity, &out.to, &message));
        let bytes = match sealed {
            Ok(bytes) => bytes,
            Err(error) => {
                fail_held(identity, out, error.text().to_string()).await?;
                continue;
            }
        };
        let mut row = OutRow {
            bytes,
            state: code::SENDING,
            ..out
        };
        let (state, note) = routed(&mut row);
        store::put::<store::Env>(identity, &store::key_env(me, &row.id), &row.bytes).await?;
        store::put::<store::Outbox>(identity, &row.id, &store::pack(&row)).await?;
        direct::push_own(&row.bytes);
        let (id, conv, shown) = (row.id, row.conv, row.shown);
        ready |= row.state == code::SENDING;
        with(|core| core.outbox.insert(id, row));
        if shown
            && update(identity, &conv, &id, |msg| {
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
    let Ok(identity) = identity() else {
        return Ok(());
    };
    if !with(|core| core.outbox.values().any(|out| out.state == code::HELD)) {
        return Ok(());
    }
    let ready = {
        let _guard = lock().await;
        release_held(&identity).await?
    };
    if ready {
        status_changed();
        want_sync();
    }
    Ok(())
}

/// Whether something of `conv` is held for a chat key.
pub fn holds(conv: &Id) -> bool {
    with(|core| {
        core.outbox
            .values()
            .any(|out| out.conv == *conv && out.state == code::HELD)
    })
}

/// A line of the user's own, appended as it is sent. Under the lock.
pub async fn append_own(
    identity: &Identity,
    conv: &Id,
    line: Msg,
    attachments: &[Vec<u8>],
) -> Result<()> {
    // (It says a later time than now where it was raised above the newest line: `send_time`.)
    arrived(identity, conv, &line.id, line.sent_ms).await?;
    append(identity, conv, line, attachments, false).await
}

/// What became of a message a carrier took: its state moves, and it
/// leaves the outbox (or stays there as `failed`, for `retry`).
pub async fn carried(id: Id, how: Carried) -> Result<()> {
    let Ok(identity) = identity() else {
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
            store::erase::<store::Outbox>(&identity, &id).await?;
            out.shown
                && update(&identity, &out.conv, &id, |msg| {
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
            store::put::<store::Outbox>(&identity, &id, &store::pack(&failed)).await?;
            with(|core| core.outbox.insert(id, failed));
            out.shown
                && update(&identity, &out.conv, &id, |msg| {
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
pub async fn offer_waiting(identity: &Identity) -> Result<()> {
    let waiting: Vec<OutRow> = with(|core| {
        core.outbox
            .values()
            .filter(|out| out.state == code::WAITING)
            .cloned()
            .collect()
    });
    for mut out in waiting {
        let (state, note) = routed(&mut out);
        if out.state == code::WAITING {
            continue;
        }
        store::put::<store::Outbox>(identity, &out.id, &store::pack(&out)).await?;
        let (id, conv, shown, mailbox) = (out.id, out.conv, out.shown, out.state == code::SENDING);
        with(|core| core.outbox.insert(id, out));
        if shown
            && update(identity, &conv, &id, |msg| {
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
pub async fn acked(identity: &Identity, id: &Id, account: Account) -> Result<()> {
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
        store::erase::<store::Outbox>(identity, id).await?;
    } else {
        store::put::<store::Outbox>(identity, id, &store::pack(&out)).await?;
        with(|core| core.outbox.insert(*id, out.clone()));
    }
    // (The channel's `ack` is the tick: written down, so that every device of the account has it.)
    if out.shown && tick(identity, &out.conv, id, account, false, pcp::now_ms()).await? {
        changed(&out.conv);
    }
    Ok(())
}

/// A message that went over a channel was not acknowledged in time, or its
/// channel closed: the SAME envelope goes by the mailbox to whoever did not
/// acknowledge it (a receiver that has it drops the second copy by its id);
/// one too large for the mailbox waits for a channel again. Under the lock.
pub async fn unacked(identity: &Identity, id: &Id) -> Result<()> {
    let Some(mut out) = with(|core| {
        core.outbox
            .get(id)
            .filter(|out| out.state == code::DIRECT)
            .cloned()
    }) else {
        return Ok(());
    };
    let (state, note) = match carrier::route(&out, false) {
        Route::Wait(why) => (code::WAITING, why),
        _ => (code::SENDING, String::new()),
    };
    out.state = state;
    store::put::<store::Outbox>(identity, id, &store::pack(&out)).await?;
    let (conv, shown) = (out.conv, out.shown);
    with(|core| core.outbox.insert(*id, out));
    if state == code::WAITING
        && shown
        && update(identity, &conv, id, |msg| {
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
pub async fn receipts_over(identity: &Identity, account: Account) -> Result<()> {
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
    save_due(identity).await?;
    for row in mine {
        if with(|core| core.convs.get(&row.conv).is_some_and(|conv| !conv.request)) {
            owe(identity, &row.conv, row.to, &row.delivered, &row.read).await?;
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
async fn take_work(identity: &Identity) -> Result<Vec<Item>> {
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
    let (me, version) = with(|core| (core.me, core.my_version()));
    let mut sends = 0;
    let mut bytes = 0;
    if version != 0 {
        for (to, parts) in with(|core| std::mem::take(&mut core.signals)) {
            items.push(Item::Signal(to, parts));
        }
        // A receipt for each account that is owed some, sealed now.
        let due: Vec<DueRow> = with(|core| {
            let n = core.due.len().min(MAX_SENDS / 2);
            core.due.drain(..n).collect()
        });
        if !due.is_empty() {
            save_due(identity).await?;
        }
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
            let Ok(sealed) = seal::seal(
                identity,
                me,
                version,
                &[pin, identity.pinned(me, version)],
                &message,
                &rand::bytes::<64>()?,
            ) else {
                continue;
            };
            let Ok(packed) = schema::pack(&ChatWire::Mail(sealed)) else {
                continue;
            };
            sends += 1;
            bytes += packed.len();
            items.push(Item::Receipt(row, packed));
        }
        // In the order they were written (several can wait at once: what was held for a chat key).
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
/// The inbox is oldest first, by id, and it is read ONLY AS FAR AS THE
/// GREATEST ID ASKED: no mail after that one is one of them.
async fn still_there(ids: &[u64]) -> Result<Vec<u64>> {
    let user = with(|core| core.user.clone());
    let last = ids.iter().copied().max().unwrap_or(0);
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
        // (By id: nothing after a mail at or past the greatest id asked is one of them.)
        let past = page.mails.last().is_some_and(|mail| mail.id >= last);
        if past || !page.more || page.end.is_none() {
            break;
        }
        after = page.end;
    }
    Ok(there)
}

/// One item by itself was refused by the chain.
async fn refused(identity: &Identity, item: Item, why: &Error) -> Result<u32> {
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
            // (Not under the lock: an open query is told the count here.)
            crate::live::settled();
            if again {
                emit().sync_wanted();
            }
        }
        // A receipt is not owed twice; an introduction that was refused is over.
        Item::Receipt(..) | Item::Signal(..) => {}
        Item::Message(id) => carried(id, Carried::Failed(why.text().to_string())).await?,
    }
    let _ = identity;
    Ok(0)
}

/// Makes transactions of the work that is pending until none is left:
/// one for everything where the chain takes it (`ack` of up to 64 mails,
/// a `send` for each receipt and each message). Called while serving a
/// view's request only: a host signs nothing a plugin starts by itself.
/// How many transactions were applied.
pub async fn flush() -> Result<u32> {
    let Ok(identity) = identity() else {
        return Ok(0);
    };
    let mut made = 0;
    for _ in 0..64 {
        let items = take_work(&identity).await?;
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
                        made += refused(&identity, item, &error).await?;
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
                            made += refused(&identity, item, &error).await?
                        }
                        Err(error) => put_back(&identity, vec![item], &error).await?,
                    }
                }
            }
            Err(error) => {
                // Not the chain's no (no reply, no fuel, no key): the work stays owed.
                put_back(&identity, items, &error).await?;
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

async fn put_back(identity: &Identity, items: Vec<Item>, why: &Error) -> Result<()> {
    for item in items {
        match item {
            Item::Ack(ids) => {
                with(|core| core.acks.extend(ids));
                // (Not under the lock: an open query is told the count here.)
                crate::live::settled();
            }
            // (An introduction is of the moment: it is not tried again.)
            Item::Signal(..) => {}
            // (What was read waits for the user's next word in its conversation again: a transaction
            // that only tries this one again is not theirs.)
            Item::Receipt(due, _) => {
                owe(identity, &due.conv, due.to, &due.delivered, &[]).await?;
                owe_read(identity, &due.conv, due.to, &due.read).await?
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
        // What is held for a chat key is looked at again: a key that appeared while nothing was heard.
        if let Ok(identity) = identity() {
            if with(|core| core.outbox.values().any(|out| out.state == code::HELD)) {
                let _guard = lock().await;
                release_held(&identity).await?;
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

// ------------------------------------------------------------ unlock, load

fn chain_id() -> Vec<u8> {
    let text = host::chain();
    psio::hex::from_hex(&text).unwrap_or_else(|_| text.into_bytes())
}

/// Reads the chain's key row of the user into memory, and pins it where
/// it is this seed's.
pub async fn read_own_row(identity: &Identity) -> Result<()> {
    let me = with(|core| core.me);
    let row = chain_keys(&[me]).await?.remove(0);
    with(|core| {
        core.chain_row = row
            .as_ref()
            .map(|row| (row.version, row.enc_key.clone(), row.sign_key.clone()))
    });
    if let (Some(row), true) = (row, with(|core| core.published())) {
        // The user's own key at this version: what verifies its own group operations.
        let mine = PinnedKey {
            account: me,
            version: row.version,
            enc: identity.public().enc,
            sign: identity.public().sign,
        };
        let new = with(|core| {
            let all = core.pins.entry(me).or_default();
            let new = !all.iter().any(|pin| pin.version == mine.version);
            if new {
                all.push(mine);
                all.sort_by_key(|pin| pin.version);
            }
            new
        });
        if new {
            let pin = PinRow {
                account: me,
                version: mine.version,
                enc: mine.enc,
                sign: mine.sign,
            };
            store::put::<store::Pin>(
                identity,
                &store::key_pin(me, mine.version),
                &store::pack(&pin),
            )
            .await?;
        }
    }
    Ok(())
}

/// Takes the seed: derives the identity, opens this device's store with
/// it and reads the chain's key row. Then the inbox is read ([`catch_up`]).
pub async fn unlock(seed: [u8; 32]) -> Result<()> {
    let user = host::user();
    let me = account(&user)?;
    let identity = Rc::new(Identity::from_seed(&seed, &chain_id()));
    let _guard = lock().await;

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

    // The small tables, whole: what opens under this seed's store key.
    let mut pins: BTreeMap<Account, Vec<PinnedKey>> = BTreeMap::new();
    for plain in store::scan::<store::Pin>(&identity).await? {
        let row: PinRow = store::unpack(&plain)?;
        pins.entry(row.account).or_default().push(PinnedKey {
            account: row.account,
            version: row.version,
            enc: row.enc,
            sign: row.sign,
        });
    }
    for all in pins.values_mut() {
        all.sort_by_key(|pin| pin.version);
    }
    let mut logs: BTreeMap<Id, Vec<OpRow>> = BTreeMap::new();
    for plain in store::scan::<store::Ops>(&identity).await? {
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
                    .map(|pin| pin.sign)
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
    for plain in store::scan::<store::Pic>(&identity).await? {
        let row: PicRow = store::unpack(&plain)?;
        pictures.insert((row.conv, row.hash));
    }
    let mut convs = BTreeMap::new();
    for plain in store::scan::<store::Conv>(&identity).await? {
        let row: ConvRow = store::unpack(&plain)?;
        convs.insert(row.id, row);
    }
    let mut state = StateMap::new(device);
    for plain in store::scan::<store::State>(&identity).await? {
        state.merge(&[store::unpack::<StateRow>(&plain)?.entry]);
    }
    let mut held: Vec<HeldRow> = Vec::new();
    for plain in store::scan::<store::Held>(&identity).await? {
        held.push(store::unpack(&plain)?);
    }
    held.sort_by_key(|row| row.at_ms);
    let mut outbox = BTreeMap::new();
    for plain in store::scan::<store::Outbox>(&identity).await? {
        let row: OutRow = store::unpack(&plain)?;
        outbox.insert(row.id, row);
    }
    let due = match store::get::<store::Meta>(&identity, store::META_DUE).await? {
        Some(plain) => store::unpack::<DueRows>(&plain)?.rows,
        None => Vec::new(),
    };
    let reads = match store::get::<store::Meta>(&identity, store::META_READS).await? {
        Some(plain) => store::unpack::<DueRows>(&plain)?.rows,
        None => Vec::new(),
    };

    // THE ACCOUNT THAT ASKED IS NO LONGER THE ONE SIGNED IN (another signed in while the store was
    // read): nothing is opened. The seed is not that account's.
    if with(|core| core.me != me) {
        return Err(Error::new(api::LOCKED));
    }
    direct::forget();
    with(|core| {
        let (epoch, started) = (core.epoch + 1, core.started);
        *core = Core {
            owned: Some(me),
            user,
            me,
            identity: Some(identity.clone()),
            epoch,
            started,
            device,
            pins,
            groups,
            pictures,
            convs,
            state: Some(state),
            held: held.into(),
            outbox,
            due,
            reads,
            ..Core::default()
        };
        if core.pending() != 0 {
            core.note_pending();
        }
    });
    read_own_row(&identity).await
}

/// At start, and whenever the events may have been missed: the pinned keys
/// are compared with the chain's rows, and the inbox is read to its end, a
/// page at a time (following `hasNextPage`, not the number of rows).
pub async fn catch_up() -> Result<()> {
    let Ok(identity) = identity() else {
        return Ok(());
    };
    let (epoch, user, me) = with(|core| (core.epoch, core.user.clone(), core.me));
    let current = || with(|core| core.epoch == epoch && core.identity.is_some());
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
                take_row(&identity, *account, row).await?;
            }
        }
        // And what is held for an account's first key: it may have opened Chat meanwhile.
        release_held(&identity).await?;
    }
    // (The ids this read is shown. At its end, a mail that was handled here and that the whole inbox does
    // not show is gone from it, acknowledged or expired, and its id is let go of. So is one that came
    // while the read was under way and after the answer that would have shown it was made: met again,
    // it is opened once more.)
    let mut shown: BTreeSet<u64> = BTreeSet::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_INBOX_PAGES {
        if !current() {
            return Ok(());
        }
        let page = answers::read_inbox(&ask(answers::inbox(&user, after.as_deref(), true)).await?)?;
        for mail in &page.mails {
            if !current() {
                return Ok(());
            }
            shown.insert(mail.id);
            process(Some(mail.id), &mail.body).await;
        }
        if !page.more || page.end.is_none() {
            with(|core| core.handled.retain(|id, _| shown.contains(id)));
            break;
        }
        after = page.end;
    }
    if with(|core| core.pending()) != 0 {
        want_sync();
    }
    Ok(())
}

thread_local! {
    /// A read that the person's action asked for ([`refresh`]) is in flight.
    static CATCHING: Cell<bool> = const { Cell::new(false) };
    /// Notified when that read is no longer in flight.
    static CAUGHT: pcp::Signal = pcp::Signal::new();
    /// How the read that was in flight last ended; none: it was let go of
    /// before its end (whoever asked for it withdrew).
    static CAUGHT_AS: RefCell<Option<Result<()>>> = const { RefCell::new(None) };
}

/// The one read in flight. However it goes (to its end, or dropped with
/// the task of a call that was withdrawn), it is in flight no more, how it
/// ended is kept, and whoever waited for it is woken.
struct Catching(Option<Result<()>>);

impl Drop for Catching {
    fn drop(&mut self) {
        let _ = CAUGHT_AS.try_with(|ended| *ended.borrow_mut() = self.0.take());
        let _ = CATCHING.try_with(|catching| catching.set(false));
        let _ = CAUGHT.try_with(pcp::Signal::notify_all);
    }
}

/// THE PERSON ACTED OR NAVIGATED (`opened`, `refresh`). WHILE THE NODE
/// SENDS THIS PLUGIN NO EVENTS that is when what came meanwhile is read:
/// once, the read that is made when the events come back ([`catch_up`]).
/// What it brings is taken as an event's would be, and the views and the
/// open queries are told what changed. While the events come nothing is
/// read: they say it all.
///
/// AT MOST ONE SUCH READ IS IN FLIGHT. Whoever asks while one is, waits
/// for it, and its end is theirs (its failure too); only where it was let
/// go of before its end does the one that waited read. Nothing here waits
/// for a time and nothing tries again: a read that failed is said to
/// whoever asked, and the next one is the person's next action.
pub async fn refresh() -> Result<()> {
    loop {
        if crate::live::followed() {
            return Ok(());
        }
        if !CATCHING.get() {
            break;
        }
        CAUGHT.with(pcp::Signal::clone).wait().await;
        if let Some(ended) = CAUGHT_AS.with(|ended| ended.borrow().clone()) {
            return ended;
        }
    }
    CATCHING.set(true);
    let mut one = Catching(None);
    let ended = catch_up().await;
    one.0 = Some(ended.clone());
    ended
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
    let Ok(identity) = identity() else {
        return Ok(());
    };
    let (me, user) = with(|core| (core.me, core.user.clone()));
    match Event::unpack(index, data) {
        Some(Event::KeysChanged(keys)) if keys.account == me => {
            let _guard = lock().await;
            read_own_row(&identity).await?;
            status_changed();
        }
        Some(Event::KeysChanged(keys)) => {
            // Only of an account whose keys are pinned here (the others are pinned when first used), or
            // that a message is held for: ITS FIRST KEY IS WHAT THE MESSAGE WAITED FOR, and it goes now.
            let (pinned, held) = with(|core| {
                (
                    core.pin(keys.account).is_some(),
                    held_for(core, keys.account),
                )
            });
            if pinned || held {
                let ready = {
                    let _guard = lock().await;
                    take_key(
                        &identity,
                        keys.account,
                        keys.version,
                        &keys.enc_key,
                        &keys.sign_key,
                    )
                    .await?;
                    held && release_held(&identity).await?
                };
                if ready {
                    status_changed();
                    want_sync();
                }
            }
        }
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
            // Another device of the account acknowledged them (or this one did): they are gone from
            // the inbox, and nothing is owed or kept for them.
            with(|core| {
                core.acks.retain(|id| !acked.ids.contains(id));
                core.handled.retain(|id, _| !acked.ids.contains(id));
            });
            // (Not under the lock: an open query is told the count here.)
            crate::live::settled();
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
            crate::live::following(true);
            for body in &update.events {
                if let Err(error) = on_event(body).await {
                    pcp::log(&format!("chat: an event was not applied: {error}"));
                }
            }
        }
        // (The subscription ended: until the next one answers, nothing of others arrives by itself.)
        crate::live::following(false);
        first = false;
        if !heard {
            let _ = host::sleep(2_000).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_core::keys::sha256;

    /// By the label's text as it is written here, and SHA-256.
    #[test]
    fn a_handled_mail_is_marked_under_the_handled_label() {
        let input = [&b"psibase chat/1/handled"[..], b"a mail"].concat();
        assert_eq!(handled_mark(b"a mail"), sha256(&input));
    }

    #[test]
    fn an_operation_issued_again_is_marked_by_a_hash_with_no_label() {
        let (conv, what) = ([3u8; 16], What::Leave);
        let input = [&conv[..], &psio::to_pssz(&what)[..]].concat();
        assert_eq!(reissue_mark(&conv, &what), sha256(&input));
    }
}
