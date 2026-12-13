//! THE DIRECT CARRIER: mail between two people who are both here, with NO
//! TRANSACTION, and the devices of one account kept alike.
//!
//! The page owns only what a browser has: the RTCPeerConnection, its data
//! channel, the dock's way to the introducer (`dock.peer`). Everything
//! else is here. (The same shape as Chat's direct carrier, written over
//! the account's published key roots: every signature and every opening
//! is the vault's, through `crate::keys`.)
//!
//! AN INTRODUCTION is an [`Intro`] (hello: "this device is open"; offer;
//! answer), SEALED to the other account's ChainMail key (to one's own for
//! one's own devices) and signed, in the schema's envelope `intro`. It
//! goes through the dock's introducer: nothing stored, no block touched.
//! A hello goes to an ACCOUNT and reaches every open dock of it; what
//! follows goes to the one instance the hello came from. One larger than
//! the introducer passes at once goes as the schema's `part`s.
//!
//! WHO THE FAR SIDE IS is decided twice, never by the routing label: the
//! introduction's signature under the sender's published keys, and then,
//! on the channel, `hello`/`proof`: each side signs the two DTLS
//! fingerprints of the session it is in, so somebody in the middle, who
//! has another certificate, cannot complete it. NOTHING BUT `hello` AND
//! `proof` IS TAKEN FROM A CHANNEL BEFORE THAT.
//!
//! WHO OFFERS: the device with the lower device id.
//! WHO IS ANSWERED: the person's own account, and accounts they have mail
//! with or are writing to now. Anybody else's introduction is dropped
//! unread: a stranger does not learn that this device is open.
//!
//! ON A VERIFIED CHANNEL (every frame an envelope of the schema):
//!   - `mail` (or its `part`s): placed by the same rules as mail from the
//!     mailbox (`engine::receive`), and answered `ack`: that is all a
//!     delivery costs. The sender waits [`ACK_MS`]; with no `ack` the
//!     same envelope goes by the mailbox.
//!   - between two devices of ONE account also: `state` (the marks: one
//!     last-writer-wins map), `draft`, and `have` / `want` / `fetched`
//!     (which messages each holds; the envelopes the other lacks).

use crate::api;
use crate::engine::{self, changed, emit, with, Arrived};
use crate::keys::{self, Peer};
use crate::rand;
use crate::store;
use chat_core::parts::{self, Assembler};
use chat_core::wire::{Entry, Fetched, Have, Space, StateEntries, Want};
use mail_core::keys::{PeerKeys, CONTEXT_HELLO, CONTEXT_INTRO, CONTEXT_PROOF};
use mail_core::schema::{self, Carrier, MailWire};
use mail_core::seal::{self, Random};
use mail_core::wire::{self, Ack, Cid, DraftRec, Hello, Id, Intro, Proof};
use mail_core::{hex, sha256};
use psibase_client_plugin::{self as pcp, Error, Result};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

/// How long a message that went over a channel waits for its `ack` before
/// the same envelope goes by the mailbox.
pub const ACK_MS: u64 = 10_000;
/// An account is said hello to at most this often.
pub const HELLO_EVERY_MS: u64 = 30_000;
/// A connection that is being made is not begun again for this long.
const STALE_MS: u64 = 3_000;
/// A connection that is not verified after this long is given up.
pub const SESSION_MS: u64 = 30_000;
/// An introduction older (or newer) than this is not acted on.
pub const INTRO_FRESH_MS: u64 = 5 * 60_000;
pub const MAX_SESSIONS: usize = 16;
const MAX_PART_SENDERS: usize = 32;
/// The bytes of an envelope in one `part` of a channel.
const FRAME_PART: usize = 15_000;

pub type Conn = [u8; 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Offering,
    Offered,
    Answering,
    Answered,
    /// The channel is open and this side's `hello` was sent.
    Hello,
    Verified,
}

struct Session {
    account: String,
    device: Id,
    instance: String,
    stage: Stage,
    at_ms: u64,
    mine: Option<Hello>,
    theirs: Option<Hello>,
    parts: Assembler,
}

/// A message on its way over channels: who still has to say they have which envelope.
struct Pending {
    at_ms: u64,
    need: Vec<(Cid, String)>,
}

#[derive(Default)]
struct Direct {
    /// What the page said of the introducer; none: nothing yet.
    up: Option<bool>,
    announced: bool,
    sessions: BTreeMap<Conn, Session>,
    helloed: BTreeMap<String, u64>,
    /// Accounts the person is writing to now (`want`): answered though there is no mail with them yet.
    wanted: BTreeMap<String, u64>,
    peer_parts: BTreeMap<(String, String), Assembler>,
    seen: VecDeque<[u8; 32]>,
    pending: BTreeMap<Id, Pending>,
}

thread_local! {
    static DIRECT: RefCell<Direct> = RefCell::new(Direct::default());
}

fn d<R>(f: impl FnOnce(&mut Direct) -> R) -> R {
    DIRECT.with(|direct| f(&mut direct.borrow_mut()))
}

fn conn_of(text: &str) -> Result<Conn> {
    mail_core::unhex::<8>(text).ok_or_else(|| Error::new("a connection's id is 16 hex digits"))
}

/// Everything is forgotten (another account, another passkey). Nothing is said.
pub fn forget() {
    d(|direct| {
        let up = direct.up;
        *direct = Direct { up, ..Direct::default() };
    });
}

fn me() -> Option<(String, Id, Peer)> {
    with(|core| if core.open { core.mine.clone().map(|mine| (core.user.clone(), core.device, mine)) } else { None })
}

// ------------------------------------------------------------ what is asked

/// How introductions travel: `host` (the dock's introducer) or `none`.
pub fn introducer() -> &'static str {
    match d(|direct| direct.up) {
        Some(true) => "host",
        _ => "none",
    }
}

fn verified(account: &str) -> Vec<Conn> {
    d(|direct| direct.sessions.iter().filter(|(_, session)| session.account == account && session.stage == Stage::Verified).map(|(conn, _)| *conn).collect())
}

/// Whether every one of these accounts has a verified channel (and there is one at all).
pub fn routable(to: &[String]) -> bool {
    !to.is_empty() && to.iter().all(|account| !verified(account).is_empty())
}

/// The other devices of `user` (the person's own account) that are connected now.
pub fn devices(user: &str) -> u32 {
    verified(user).len() as u32
}

pub fn channels() -> Vec<api::Channel> {
    let me = with(|core| core.user.clone());
    d(|direct| direct.sessions.iter().map(|(conn, session)| api::Channel { cid: hex(conn), account: session.account.clone(), device: hex(&session.device), own: session.account == me, verified: session.stage == Stage::Verified }).collect())
}

// ---------------------------------------------------------------- frames

fn frame(conn: &Conn, message: &MailWire) {
    match schema::pack(message) {
        Ok(bytes) => emit().rtc_send(hex(conn), bytes),
        Err(_) => pcp::log("mail: a frame was not packed"),
    }
}

/// A packed `mail` envelope over one channel: whole, or as parts.
fn send_envelope(conn: &Conn, packed: &[u8]) {
    if packed.len() <= wire::MAX_FRAME {
        return emit().rtc_send(hex(conn), packed.to_vec());
    }
    match parts::split(packed, FRAME_PART) {
        Ok(all) => all.into_iter().for_each(|part| frame(conn, &MailWire::Part(part))),
        Err(_) => pcp::log("mail: an envelope too large for a channel was not sent"),
    }
}

/// THE DIRECT ROUTE of a message: each envelope to every verified channel
/// of each of its readers, who then have [`ACK_MS`] to say they have it.
pub fn carry(id: Id, envelopes: &[(Cid, Vec<u8>, Vec<String>)]) {
    let mut need = Vec::new();
    for (cid, packed, to) in envelopes {
        for account in to {
            for conn in verified(account) {
                send_envelope(&conn, packed);
            }
            need.push((*cid, account.clone()));
        }
    }
    d(|direct| direct.pending.insert(id, Pending { at_ms: pcp::now_ms(), need }));
}

/// What this device took (sent, or received) goes to the person's other open devices, as it is.
pub fn push_own(packed: &[u8]) {
    if !with(|core| core.settings.sync_devices) {
        return;
    }
    let me = with(|core| core.user.clone());
    for conn in verified(&me) {
        send_envelope(&conn, packed);
    }
}

fn state_frames(entries: &[Entry]) -> Vec<MailWire> {
    let mut frames = Vec::new();
    let (mut some, mut size) = (Vec::new(), 0usize);
    for entry in entries {
        let weight = entry.key.len() + entry.value.len() + 64;
        if !some.is_empty() && (some.len() >= 64 || size + weight > 12_000) {
            frames.push(MailWire::State(StateEntries { entries: std::mem::take(&mut some) }));
            size = 0;
        }
        size += weight;
        some.push(entry.clone());
    }
    if !some.is_empty() {
        frames.push(MailWire::State(StateEntries { entries: some }));
    }
    frames
}

/// Marks written here go to the person's other open devices at once.
pub fn push_state(entries: &[Entry]) {
    if entries.is_empty() || !with(|core| core.settings.sync_devices) {
        return;
    }
    let me = with(|core| core.user.clone());
    let own = verified(&me);
    for message in if own.is_empty() { Vec::new() } else { state_frames(entries) } {
        own.iter().for_each(|conn| frame(conn, &message));
    }
}

/// A draft written (or discarded) here goes to the person's other open devices.
pub fn push_draft(draft: &DraftRec) {
    if !with(|core| core.settings.sync_devices) {
        return;
    }
    let me = with(|core| core.user.clone());
    for conn in verified(&me) {
        frame(&conn, &MailWire::Draft(draft.clone()));
    }
}

// --------------------------------------------------------- introductions

fn random() -> Result<Random> {
    Ok(Random { content_key: rand::bytes()?, nonce: rand::bytes()?, ephemeral: rand::bytes()? })
}

/// Seals one introduction for `account` and hands it to the introducer
/// (to `instance`; "": every instance of the account).
async fn send_intro(account: &str, instance: &str, to_device: Option<Id>, conn: Conn, kind: u8, sdp: String) -> Result<()> {
    let Some((user, device, mine)) = me() else { return Ok(()) };
    let reader = if account == user { mine.clone() } else { engine::lookup(&[account.to_string()]).await?.remove(0).map_err(|_| Error::new("that account has published no keys"))? };
    let intro = Intro { from_device: device, to_device, cid: conn, kind, sdp, at_ms: pcp::now_ms() };
    let plain = wire::pack(&intro, wire::MAX_MAIL).map_err(|_| Error::new("the introduction is too large"))?;
    let readers: Vec<(&str, &dyn PeerKeys)> = vec![(account, &*reader.keys as &dyn PeerKeys)];
    let unsigned = seal::seal(CONTEXT_INTRO, &user, mine.keys.version(), &readers, &plain, &random()?, true).map_err(|_| Error::new("the introduction could not be sealed"))?;
    let signature = keys::sign(&mine, vec![(unsigned.digest, CONTEXT_INTRO)]).await?.pop().ok_or_else(|| Error::new("the vault did not sign"))?;
    let bytes = schema::pack(&MailWire::Intro(unsigned.signed(signature))).map_err(|_| Error::new("the introduction is too large"))?;
    if bytes.len() > wire::MAX_PEER {
        // An offer with many candidates is larger than the introducer passes at once: nothing is cut out of
        // it; it goes as `part`s and the other side opens the whole as the sealed, signed `intro` it is.
        let all = parts::split(&bytes, wire::PEER_PART_BYTES).map_err(|_| Error::new("the introduction is too large for the introducer"))?;
        for part in all {
            let packed = schema::pack(&MailWire::Part(part)).map_err(|_| Error::new("the introduction is too large for the introducer"))?;
            emit().peer_send(account.to_string(), instance.to_string(), packed);
        }
    } else {
        emit().peer_send(account.to_string(), instance.to_string(), bytes);
    }
    Ok(())
}

/// Connections that never were verified are given up.
fn sweep(now: u64) {
    let stale: Vec<Conn> = d(|direct| direct.sessions.iter().filter(|(_, session)| session.stage != Stage::Verified && now.saturating_sub(session.at_ms) > SESSION_MS).map(|(conn, _)| *conn).collect());
    for conn in stale {
        d(|direct| direct.sessions.remove(&conn));
        emit().rtc_close(hex(&conn));
    }
}

/// The page says whether the introducer can be reached (it is in the
/// dock). IT IS SAID BY A PAGE THAT JUST STARTED: the connections of the
/// page before it went with that page, so none is kept.
pub async fn intro_state(up: bool) -> Result<()> {
    let old: Vec<Conn> = d(|direct| {
        direct.up = Some(up);
        direct.announced = false;
        direct.helloed.clear();
        std::mem::take(&mut direct.sessions).into_keys().collect()
    });
    for conn in &old {
        emit().rtc_close(hex(conn));
    }
    emit().status();
    announce().await
}

/// THE PERSON'S OWN OTHER DEVICES are said hello to, once the introducer
/// is up and the mail is open: one sealed hello to the person's own
/// account, which reaches every other dock it is open in.
pub async fn announce() -> Result<()> {
    let Some((user, _, _)) = me() else { return Ok(()) };
    if !with(|core| core.settings.sync_devices) || d(|direct| direct.up != Some(true) || std::mem::replace(&mut direct.announced, true)) {
        return Ok(());
    }
    if let Err(error) = send_intro(&user, "", None, [0; 8], wire::INTRO_HELLO, String::new()).await {
        pcp::log(&format!("mail: this account's other devices were not said hello to: {error}"));
    }
    Ok(())
}

/// A CHANNEL TO THESE ACCOUNTS IS WANTED (the person is writing to them):
/// each that has no connection and was not said hello to lately is sent
/// one hello. Nothing is spent: with no introducer nothing is sent.
pub async fn want(accounts: &[String]) -> Result<()> {
    let Some((user, _, _)) = me() else { return Ok(()) };
    if d(|direct| direct.up) != Some(true) {
        return Ok(());
    }
    let now = pcp::now_ms();
    sweep(now);
    let targets: Vec<String> = d(|direct| {
        let room = MAX_SESSIONS.saturating_sub(direct.sessions.len());
        for account in accounts {
            direct.wanted.insert(account.clone(), now);
        }
        accounts
            .iter()
            .filter(|account| **account != user && !direct.sessions.values().any(|session| session.account == **account))
            .filter(|account| direct.helloed.get(*account).is_none_or(|at| now.saturating_sub(*at) >= HELLO_EVERY_MS))
            .take(room)
            .cloned()
            .collect()
    });
    for account in targets {
        d(|direct| direct.helloed.insert(account.clone(), now));
        // (An account with no keys cannot be sealed to: nothing is sent, and the message goes as it would.)
        if let Err(error) = send_intro(&account, "", None, [0; 8], wire::INTRO_HELLO, String::new()).await {
            pcp::log(&format!("mail: {account} was not said hello to: {error}"));
        }
    }
    Ok(())
}

/// What the page learned: a send found nobody at that account.
pub async fn presence(said: Vec<(String, bool)>) -> Result<()> {
    for (account, online) in said {
        if !online {
            let gone: Vec<Conn> = d(|direct| direct.sessions.iter().filter(|(_, session)| session.account == account && session.stage != Stage::Verified).map(|(conn, _)| *conn).collect());
            for conn in gone {
                d(|direct| direct.sessions.remove(&conn));
                emit().rtc_close(hex(&conn));
            }
        }
    }
    announce().await
}

/// Whether an introduction of this account is answered: mail with them is here, or the person is writing to them.
fn known(account: &str) -> bool {
    let now = pcp::now_ms();
    d(|direct| direct.wanted.get(account).is_some_and(|at| now.saturating_sub(*at) < 30 * 60_000)) || with(|core| core.msgs.values().any(|stored| stored.mail.from == account || (stored.mine && stored.mail.recipients().any(|to| to == account))))
}

/// A blob that came through the dock's introducer. Under the turn.
pub async fn peer_in(from: &str, instance: &str, bytes: &[u8]) -> Result<()> {
    match schema::open(Carrier::Peer, bytes, false) {
        Ok((MailWire::Intro(sealed), None)) => intro_in(from, instance, sealed).await,
        Ok((MailWire::Part(part), None)) => {
            let whole = d(|direct| {
                let key = (from.to_string(), instance.to_string());
                if !direct.peer_parts.contains_key(&key) && direct.peer_parts.len() >= MAX_PART_SENDERS {
                    direct.peer_parts.clear();
                }
                let done = direct.peer_parts.entry(key.clone()).or_insert_with(|| Assembler::new(2)).push(part);
                if !matches!(done, Ok(None)) {
                    direct.peer_parts.remove(&key);
                }
                done.ok().flatten()
            });
            match whole.map(|whole| schema::open(Carrier::Peer, &whole, true)) {
                Some(Ok((MailWire::Intro(sealed), None))) => intro_in(from, instance, sealed).await,
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

async fn intro_in(from: &str, instance: &str, sealed: wire::SealedMail) -> Result<()> {
    let Some((user, device, mine)) = me() else { return Ok(()) };
    if sealed.header.from != from || (from != user && !known(from)) {
        // A stranger learns nothing, not even that somebody is here.
        return Ok(());
    }
    if from == user && !with(|core| core.settings.sync_devices) {
        return Ok(());
    }
    let digest = seal::digest(&sealed);
    if d(|direct| direct.seen.contains(&digest)) {
        return Ok(());
    }
    let sender = if from == user { mine.clone() } else { match engine::lookup(&[from.to_string()]).await?.remove(0) { Ok(sender) => sender, Err(_) => return Ok(()) } };
    if !seal::verify(&sealed, &*sender.keys, CONTEXT_INTRO) {
        pcp::log(&format!("mail: an introduction said to be of {from} is not signed by it"));
        return Ok(());
    }
    let Ok((eph, slot)) = seal::slot_of(&sealed, &user, keys::boxes()) else { return Ok(()) };
    if slot.version != mine.keys.version() {
        return Ok(());
    }
    let Some(secret) = keys::decap(&mine, vec![(eph, CONTEXT_INTRO)]).await?.pop() else { return Ok(()) };
    let Ok(plain) = seal::open(CONTEXT_INTRO, &sealed, &user, &secret, keys::boxes()) else { return Ok(()) };
    let Ok(intro) = wire::unpack::<Intro>(&plain, wire::MAX_MAIL) else { return Ok(()) };
    let now = pcp::now_ms();
    if now.abs_diff(intro.at_ms) > INTRO_FRESH_MS || intro.from_device == device || intro.to_device.is_some_and(|to| to != device) {
        return Ok(());
    }
    d(|direct| {
        direct.seen.push_back(digest);
        if direct.seen.len() > 128 {
            direct.seen.pop_front();
        }
    });
    sweep(now);
    let theirs = intro.from_device;
    let existing: Option<(Conn, Stage, u64)> = d(|direct| direct.sessions.iter().find(|(_, session)| session.account == from && session.device == theirs).map(|(conn, session)| (*conn, session.stage, session.at_ms)));
    match intro.kind {
        wire::INTRO_HELLO => {
            match existing {
                // A hello to everybody from a device there is a connection to: its page started again, and
                // whatever there was went with the page before it.
                Some((conn, _, _)) if intro.to_device.is_none() => drop_session(&conn),
                Some((conn, stage, at)) if stage != Stage::Verified && now.saturating_sub(at) > STALE_MS => drop_session(&conn),
                Some(_) => return Ok(()),
                None => {}
            }
            if d(|direct| direct.sessions.len()) >= MAX_SESSIONS {
                return Ok(());
            }
            if device < theirs {
                // THE LOWER DEVICE ID OFFERS.
                let conn = rand::bytes::<8>()?;
                open_session(conn, from, theirs, instance, Stage::Offering, now);
                emit().rtc_offer(hex(&conn), from.to_string(), hex(&theirs));
            } else if intro.to_device.is_none() {
                // It offers: it is told that this device is here, and which it is.
                if let Err(error) = send_intro(from, instance, Some(theirs), [0; 8], wire::INTRO_HELLO, String::new()).await {
                    pcp::log(&format!("mail: a hello was not answered: {error}"));
                }
            }
        }
        wire::INTRO_OFFER => {
            // Only the device with the lower id offers, and to this device by name.
            if intro.to_device != Some(device) || theirs >= device || intro.cid == [0; 8] {
                return Ok(());
            }
            if let Some((conn, _, _)) = existing {
                drop_session(&conn);
            }
            if d(|direct| direct.sessions.len() >= MAX_SESSIONS || direct.sessions.contains_key(&intro.cid)) {
                return Ok(());
            }
            open_session(intro.cid, from, theirs, instance, Stage::Answering, now);
            emit().rtc_answer(hex(&intro.cid), from.to_string(), hex(&theirs), intro.sdp);
        }
        wire::INTRO_ANSWER => {
            let ours = d(|direct| {
                let session = direct.sessions.get_mut(&intro.cid).filter(|session| session.account == from && session.device == theirs && session.stage == Stage::Offered)?;
                session.stage = Stage::Answered;
                Some(())
            });
            if ours.is_some() {
                emit().rtc_accept(hex(&intro.cid), intro.sdp);
            }
        }
        _ => {}
    }
    Ok(())
}

fn open_session(conn: Conn, account: &str, device: Id, instance: &str, stage: Stage, now: u64) {
    d(|direct| direct.sessions.insert(conn, Session { account: account.to_string(), device, instance: instance.to_string(), stage, at_ms: now, mine: None, theirs: None, parts: Assembler::new(4) }));
}

/// A connection is over: the page closes it. (What was on its way over it
/// goes by the mailbox when its time is up: [`overdue`].)
fn drop_session(conn: &Conn) {
    if let Some(session) = d(|direct| direct.sessions.remove(conn)) {
        emit().rtc_close(hex(conn));
        if session.stage == Stage::Verified {
            emit().status();
        }
    }
}

// ------------------------------------------------- what the page reports

/// The offer or the answer the page made for `conn`, with its candidates.
pub async fn rtc_local(conn: &str, sdp: String) -> Result<()> {
    let conn = conn_of(conn)?;
    let Some((account, device, instance, stage)) = d(|direct| direct.sessions.get(&conn).map(|session| (session.account.clone(), session.device, session.instance.clone(), session.stage))) else { return Ok(()) };
    let (kind, next) = match stage {
        Stage::Offering => (wire::INTRO_OFFER, Stage::Offered),
        Stage::Answering => (wire::INTRO_ANSWER, Stage::Answered),
        _ => return Ok(()),
    };
    if sdp.len() > wire::MAX_SDP {
        drop_session(&conn);
        return Ok(());
    }
    match send_intro(&account, &instance, Some(device), conn, kind, sdp).await {
        Ok(()) => {
            d(|direct| direct.sessions.get_mut(&conn).map(|session| session.stage = next));
        }
        Err(error) => {
            pcp::log(&format!("mail: a connection to {account} was given up: {error}"));
            drop_session(&conn);
        }
    }
    Ok(())
}

/// The data channel of `conn` is open: this side's `hello`, which names
/// the two DTLS fingerprints the page read from the descriptions it applied.
pub async fn rtc_open(conn: &str, fp_local: Vec<u8>, fp_remote: Vec<u8>) -> Result<()> {
    let conn = conn_of(conn)?;
    let Some((user, device, mine)) = me() else { return Ok(()) };
    let ready = d(|direct| direct.sessions.get(&conn).is_some_and(|session| matches!(session.stage, Stage::Offered | Stage::Answered)));
    let (Ok(fp_local), Ok(fp_remote), true) = (<[u8; 32]>::try_from(fp_local), <[u8; 32]>::try_from(fp_remote), ready) else {
        drop_session(&conn);
        return Ok(());
    };
    let mut hello = Hello { account: user, version: mine.keys.version(), device, nonce: rand::bytes::<32>()?, fp_local, fp_remote, sig: Vec::new() };
    hello.sig = keys::sign(&mine, vec![(seal::hello_digest(&hello), CONTEXT_HELLO)]).await?.pop().ok_or_else(|| Error::new("the vault did not sign"))?;
    d(|direct| {
        if let Some(session) = direct.sessions.get_mut(&conn) {
            session.mine = Some(hello.clone());
            session.stage = Stage::Hello;
        }
    });
    frame(&conn, &MailWire::Hello(hello));
    Ok(())
}

pub async fn rtc_closed(conn: &str) -> Result<()> {
    let conn = conn_of(conn)?;
    let Some(session) = d(|direct| direct.sessions.remove(&conn)) else { return Ok(()) };
    if session.account == with(|core| core.user.clone()) {
        // The person's other device went: the account's devices are said hello to again at the page's next turn.
        d(|direct| direct.announced = false);
    }
    if session.stage == Stage::Verified {
        emit().status();
    }
    Ok(())
}

/// One frame of the channel `conn`. Under the turn.
pub async fn rtc_frame(conn: &str, bytes: Vec<u8>) -> Result<()> {
    let conn = conn_of(conn)?;
    match d(|direct| direct.sessions.get(&conn).map(|session| session.stage)) {
        Some(Stage::Hello) => handshake(&conn, &bytes).await,
        Some(Stage::Verified) => channel(&conn, &bytes).await,
        // No such connection, or one whose channel the page never said was open.
        _ => Ok(()),
    }
}

/// BEFORE THE CHANNEL IS VERIFIED: `hello` and `proof`, and nothing else.
async fn handshake(conn: &Conn, bytes: &[u8]) -> Result<()> {
    let Some((user, _, my_keys)) = me() else { return Ok(()) };
    let Some((account, device, mine, theirs)) = d(|direct| direct.sessions.get(conn).and_then(|session| Some((session.account.clone(), session.device, session.mine.clone()?, session.theirs.clone())))) else { return Ok(()) };
    let refuse = |why: &str| {
        pcp::log(&format!("mail: the channel to {account} was not verified and is closed: {why}"));
        drop_session(conn);
    };
    let sender = if account == user { my_keys.clone() } else { match engine::lookup(std::slice::from_ref(&account)).await?.remove(0) { Ok(sender) => sender, Err(_) => return Ok(refuse("the account has no keys")) } };
    match schema::open(Carrier::Channel, bytes, false) {
        Ok((MailWire::Hello(hello), None)) => {
            if theirs.is_some() {
                return Ok(());
            }
            if hello.account != account || hello.device != device {
                return Ok(refuse("its hello is of another account or device than the one that was introduced"));
            }
            if !seal::verify_hello(&hello, &*sender.keys, &mine.fp_local, &mine.fp_remote) {
                return Ok(refuse("its hello is not signed by the account for this session"));
            }
            let sig = keys::sign(&my_keys, vec![(seal::proof_digest(&mine, &hello), CONTEXT_PROOF)]).await?.pop().ok_or_else(|| Error::new("the vault did not sign"))?;
            d(|direct| direct.sessions.get_mut(conn).map(|session| session.theirs = Some(hello)));
            frame(conn, &MailWire::Proof(Proof { sig }));
            Ok(())
        }
        Ok((MailWire::Proof(proof), None)) => match theirs {
            Some(theirs) if seal::verify_proof(&proof, &theirs, &mine, &*sender.keys) => now_verified(conn, &account, account == user).await,
            _ => Ok(refuse("its proof")),
        },
        // Anything else before the proof is not looked at.
        _ => Ok(()),
    }
}

async fn now_verified(conn: &Conn, account: &str, own: bool) -> Result<()> {
    d(|direct| direct.sessions.get_mut(conn).map(|session| session.stage = Stage::Verified));
    emit().status();
    changed("");
    pcp::log(&format!("mail: a verified channel to {account}"));
    if own {
        // TWO DEVICES OF ONE ACCOUNT: each says all its marks and drafts, and which messages it holds.
        let (entries, drafts, ids): (Vec<Entry>, Vec<DraftRec>, Vec<Id>) = with(|core| (core.marks.entries().cloned().collect(), core.drafts.values().cloned().collect(), core.msgs.keys().copied().collect()));
        state_frames(&entries).iter().for_each(|message| frame(conn, message));
        drafts.iter().for_each(|draft| frame(conn, &MailWire::Draft(draft.clone())));
        let space = Space { kind: wire::SPACE_ENVELOPES, conv: [0; 16] };
        if ids.is_empty() {
            frame(conn, &MailWire::Have(Have { space, more: false, ids: Vec::new() }));
        }
        let chunks: Vec<&[Id]> = ids.chunks(900).collect();
        for (n, chunk) in chunks.iter().enumerate() {
            frame(conn, &MailWire::Have(Have { space: space.clone(), more: n + 1 < chunks.len(), ids: chunk.to_vec() }));
        }
    }
    Ok(())
}

/// A frame of a verified channel.
async fn channel(conn: &Conn, bytes: &[u8]) -> Result<()> {
    let Some((account, own)) = d(|direct| direct.sessions.get(conn).map(|session| session.account.clone())).map(|account| {
        let own = account == with(|core| core.user.clone());
        (account, own)
    }) else {
        return Ok(());
    };
    let carrier = if own { Carrier::Own } else { Carrier::Channel };
    let Ok((message, _)) = schema::open(carrier, bytes, false) else {
        pcp::log(&format!("mail: a frame of {account} was dropped"));
        return Ok(());
    };
    match message {
        MailWire::Mail(_) => mail(conn, &account, own, bytes.to_vec()).await,
        MailWire::Part(part) => match d(|direct| direct.sessions.get_mut(conn).map(|session| session.parts.push(part))) {
            Some(Ok(Some(whole))) => mail(conn, &account, own, whole).await,
            _ => Ok(()),
        },
        MailWire::Ack(ack) if !own => acked(&account, &ack.ids).await,
        MailWire::State(entries) if own => engine::merge_marks(&entries.entries).await,
        MailWire::Draft(draft) if own => engine::merge_draft(draft).await,
        MailWire::Have(have) if own => {
            // What the other device holds and this one does not is asked for.
            let lacking: Vec<Id> = with(|core| have.ids.iter().filter(|id| !core.msgs.contains_key(*id) && !core.facts(id).gone).copied().collect());
            for chunk in lacking.chunks(900) {
                frame(conn, &MailWire::Want(Want { space: have.space.clone(), ids: chunk.to_vec() }));
            }
            Ok(())
        }
        MailWire::Want(want) if own => {
            let key = with(|core| core.key);
            let (mut sent, mut missing) = (0u32, 0u32);
            for id in &want.ids {
                let cids = with(|core| core.msgs.get(id).map(|stored| stored.cids.clone()));
                let mut any = false;
                for cid in cids.unwrap_or_default() {
                    if let Some(packed) = store::get::<store::Env>(&key, &cid).await? {
                        send_envelope(conn, &packed);
                        any = true;
                    }
                }
                if any {
                    sent += 1;
                } else {
                    missing += 1;
                }
            }
            frame(conn, &MailWire::Fetched(Fetched { space: want.space, sent, missing }));
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Mail a verified channel brought: placed like any mail. From another
/// account it is acknowledged ON THE CHANNEL (no transaction).
async fn mail(conn: &Conn, account: &str, own: bool, packed: Vec<u8>) -> Result<()> {
    let cid = sha256(&[&packed]);
    let took = engine::receive(vec![Arrived { cid, packed, from: if own { None } else { Some(account.to_string()) }, direct: !own }]).await?;
    if !own && took.have.contains(&cid) {
        frame(conn, &MailWire::Ack(Ack { ids: vec![cid] }));
    }
    Ok(())
}

/// `account` says it has these envelopes: a message every reader has is sent, and it cost nothing.
async fn acked(account: &str, cids: &[Cid]) -> Result<()> {
    let done: Vec<Id> = d(|direct| {
        let mut done = Vec::new();
        for (id, pending) in direct.pending.iter_mut() {
            pending.need.retain(|(cid, to)| !(to == account && cids.contains(cid)));
            if pending.need.is_empty() {
                done.push(*id);
            }
        }
        done.iter().for_each(|id| drop(direct.pending.remove(id)));
        done
    });
    for id in done {
        engine::delivered(&id).await?;
    }
    Ok(())
}

/// What went over a channel and was not acknowledged in [`ACK_MS`] goes by
/// the mailbox, the same envelopes; a send that a closed page left half
/// done too. Under the turn (the mailbox read calls it).
pub async fn overdue() -> Result<()> {
    let now = pcp::now_ms();
    let late: Vec<Id> = d(|direct| {
        let late: Vec<Id> = direct.pending.iter().filter(|(_, pending)| now.saturating_sub(pending.at_ms) >= ACK_MS).map(|(id, _)| *id).collect();
        late.iter().for_each(|id| drop(direct.pending.remove(id)));
        late
    });
    let waiting = d(|direct| direct.pending.keys().copied().collect::<Vec<Id>>());
    let stuck: Vec<Id> = with(|core| core.msgs.iter().filter(|(id, stored)| stored.mine && stored.state == store::code::SENDING && !waiting.contains(id) && now.saturating_sub(stored.at_ms) >= ACK_MS).map(|(id, _)| *id).collect());
    for id in late.into_iter().chain(stuck) {
        if let Err(error) = engine::by_mailbox(&id).await {
            pcp::log(&format!("mail: a message that did not arrive directly: {error}"));
        }
    }
    Ok(())
}
