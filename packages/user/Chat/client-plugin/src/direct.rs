//! THE DIRECT CARRIER: verified data channels between two DEVICES (of two
//! accounts, or of one), introduced with no transaction.
//!
//! The page owns only what a browser has: the RTCPeerConnection, its data
//! channel, the dock's way to the introducer. Everything else is here: who
//! is introduced to whom, what an introduction says, whether the far side
//! is who it says, what goes over a channel and what is taken from one.
//!
//! AN INTRODUCTION is a `Message` whose body is `Intro` (`Hello`: "this
//! device is open"; `Offer { sdp }`; `Answer { sdp }`; `Bye`), SEALED to the
//! other account's pinned key in Chat (to one's own for one's own devices) and
//! signed, in the schema's envelope `intro`. It travels
//!   - through the dock's introducer (`peer_send` to the page, `peer_in`
//!     from it): no transaction, nothing stored. A `Hello` goes to an
//!     ACCOUNT, so it reaches every instance (every open dock) of it: that
//!     is how a person's own devices, and the several devices of somebody
//!     else, are found. What follows is addressed to the ONE instance the
//!     hello came from. One that is larger than the introducer passes at
//!     once (4096 bytes: an offer with many candidates) goes as the
//!     schema's `part`s and is put together on the other side;
//!   - or, ONLY WHERE THE PAGE SAYS THERE IS NO INTRODUCER
//!     (`intro_state(false)`: it is not in the dock), by the chain's
//!     `signal` (THE LABELLED FALLBACK: a transaction each, parts above
//!     1900 bytes, and only when a message is being sent: `want(.., true)`).
//! An instance id is a routing label. WHO THE FAR SIDE IS is decided twice,
//! and never by the label: the introduction's signature under the sender's
//! pinned chain key (before anything in it is acted on), and then, on the
//! channel itself, the `hello`/`proof` handshake (`chat_core::hello`): each
//! side signs the two DTLS fingerprints of the session it is in, so
//! somebody in the middle, who has another certificate, cannot complete it.
//! NOTHING BUT `hello` AND `proof` IS TAKEN FROM A CHANNEL BEFORE THAT.
//!
//! WHO OFFERS: the device with the LOWER device id. A `Hello` from a device
//! with a higher id is answered with an offer; one from a lower id with a
//! `Hello` addressed to it, so that it offers.
//!
//! WHO IS ANSWERED: the user's own account, and accounts the user knows
//! (`Core::known`). An introduction from anybody else is dropped unread: a
//! stranger does not learn that this device is open.
//!
//! ON A VERIFIED CHANNEL (every frame an envelope of Chat's schema):
//!   - `mail` (and `part`s of one above 16 KiB): placed by the same
//!     pipeline as mail from the chain (`engine::place_from`); from another
//!     account it is answered `ack`, and that is all "delivered" costs;
//!   - `ack`: the account has the message (`engine::acked`);
//!   - `typing`;
//!   - between two devices of ONE account also the reconciliation
//!     ([`crate::own`]): the calls `sync` (`summary` -> `have`) and `fetch`
//!     (`want` -> `fetched`), paired by `Pairing`, and `state` frames.

use crate::calls;
use crate::engine::{self, changed, emit, hex, keyring, lock, name, with, Placed, Source};
use crate::keyring::Keyring;
use crate::own;
use crate::rand;
use crate::store::{code, OutRow};
use chat_client_api as api;
use chat_core::parts::{self, Assembler};
use chat_core::receive::Received;
use chat_core::recon::{self, Collector};
use chat_core::schema::{self, Carrier, ChatWire, Messages};
use chat_core::seal::{self, Kind};
use chat_core::wire::{
    self, Account, Body, Entry, Hello, Intro, IntroWhat, Message, Sdp, Sealed, Space, StateEntries,
};
use chat_core::{conv, hello, Id};
use psibase_client_plugin::message_calls::{Heard, Pairing};
use psibase_client_plugin::{self as pcp, host, Error, Result};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

/// How long a message that went over a channel waits for its `Ack` before
/// the same envelope goes by the mailbox.
pub const ACK_MS: u64 = 10_000;
/// An account is said `Hello` to at most this often.
pub const HELLO_EVERY_MS: u64 = 30_000;
/// A connection that is being made is not begun again for this long.
const STALE_MS: u64 = 3_000;
/// A connection that is not verified after this long is given up.
pub const SESSION_MS: u64 = 30_000;
/// An introduction older (or newer) than this is not acted on.
pub const INTRO_FRESH_MS: u64 = 5 * 60_000;
/// For how long what the page said of an account's presence is believed.
pub const PRESENCE_FRESH_MS: u64 = 90_000;
/// The most connections at once.
pub const MAX_SESSIONS: usize = 16;
/// From how many senders pieces of introductions are kept at once.
const MAX_PART_SENDERS: usize = 32;
/// The most requests of a reconciliation that wait at once.
const SYNC_WINDOW: usize = 12;

pub type Cid = [u8; 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The page is making the offer.
    Offering,
    /// The offer was sent: its answer is waited for.
    Offered,
    /// The page is making the answer.
    Answering,
    /// The answer was sent, or taken: the channel is waited for.
    Answered,
    /// The channel is open and this side's `hello` was sent.
    Hello,
    Verified,
}

struct Session {
    account: Account,
    device: Id,
    /// The instance of `account` the introductions go to ("": by the chain).
    instance: String,
    /// Its introductions travel by the chain's signal.
    chain: bool,
    stage: Stage,
    at_ms: u64,
    verified_ms: u64,
    mine: Option<Hello>,
    theirs: Option<Hello>,
    parts: Assembler,
    // ---- between two devices of one account ----
    pairing: Pairing<ChatWire, Account, Id>,
    collector: Collector,
    /// The request whose `have` frames are being gathered.
    collecting: Option<u64>,
    /// The spaces still to ask about.
    queue: VecDeque<Space>,
    // ---- what it cost ----
    intro_out: u32,
    intro_in: u32,
}

#[derive(Default)]
struct Direct {
    /// What the page said of the introducer; none: nothing yet.
    up: Option<bool>,
    /// The account's own devices were said hello to since the page said so.
    announced: bool,
    sessions: BTreeMap<Cid, Session>,
    helloed: BTreeMap<Account, u64>,
    present: BTreeMap<Account, (bool, u64)>,
    /// Parts of introductions that come as signals, by sender.
    signal_parts: BTreeMap<Account, Assembler>,
    /// Parts of introductions that come through the dock's introducer, by sender and its instance.
    peer_parts: BTreeMap<(Account, String), Assembler>,
    /// The introductions seen (replays are dropped).
    seen: VecDeque<Id>,
    /// Bytes of introductions that belong to no connection yet: (out, in).
    loose: BTreeMap<Account, (u32, u32)>,
}

thread_local! {
    static DIRECT: RefCell<Direct> = RefCell::new(Direct::default());
}

fn d<R>(f: impl FnOnce(&mut Direct) -> R) -> R {
    DIRECT.with(|direct| f(&mut direct.borrow_mut()))
}

fn cid_of(text: &str) -> Result<Cid> {
    psio::hex::from_hex(text)
        .ok()
        .and_then(|bytes| Cid::try_from(bytes).ok())
        .ok_or_else(|| Error::new("a connection's id is 16 hex digits"))
}

/// Everything is forgotten (Chat was opened anew, or closed). Nothing is said.
pub fn forget() {
    d(|direct| {
        let up = direct.up;
        *direct = Direct {
            up,
            ..Direct::default()
        };
    });
}

// ------------------------------------------------------------ what is asked

/// How introductions travel: `provider`, `chain` or `none`.
pub fn introducer() -> &'static str {
    match d(|direct| direct.up) {
        Some(true) => "provider",
        Some(false) => "chain",
        None => "none",
    }
}

fn verified(account: Account) -> Vec<Cid> {
    d(|direct| {
        direct
            .sessions
            .iter()
            .filter(|(_, session)| session.account == account && session.stage == Stage::Verified)
            .map(|(cid, _)| *cid)
            .collect()
    })
}

/// Whether every one of these accounts has a verified channel to at least
/// one of its devices (and there is one at all).
pub fn routable(to: &[Account]) -> bool {
    !to.is_empty()
        && d(|direct| {
            to.iter().all(|account| {
                direct
                    .sessions
                    .values()
                    .any(|session| session.account == *account && session.stage == Stage::Verified)
            })
        })
}

/// Whether the account is here: a verified channel, or the page said so lately.
pub fn online(account: Account) -> bool {
    let now = pcp::now_ms();
    routable(&[account])
        || d(|direct| {
            direct
                .present
                .get(&account)
                .is_some_and(|(online, at)| *online && now.saturating_sub(*at) < PRESENCE_FRESH_MS)
        })
}

pub fn channels() -> Vec<api::Channel> {
    let me = with(|core| core.me);
    d(|direct| {
        direct
            .sessions
            .iter()
            .map(|(cid, session)| api::Channel {
                cid: hex(cid),
                account: name(session.account),
                device: hex(&session.device),
                own: session.account == me,
                verified: session.stage == Stage::Verified,
                via: if session.chain { "chain" } else { "provider" }.to_string(),
                intro_out: session.intro_out,
                intro_in: session.intro_in,
                verified_ms: session.verified_ms,
            })
            .collect()
    })
}

// ---------------------------------------------------------------- frames

fn frame(cid: &Cid, message: &ChatWire) {
    match schema::pack(message) {
        Ok(bytes) => emit().rtc_send(hex(cid), bytes),
        Err(_) => pcp::log("chat: a frame was not packed"),
    }
}

/// A packed `mail` envelope over one channel: whole, or as parts.
fn send_mail(cid: &Cid, bytes: &[u8]) {
    if wire::fits_frame(bytes.len()) {
        return emit().rtc_send(hex(cid), bytes.to_vec());
    }
    match parts::split(bytes, wire::MAX_PART_BYTES) {
        Ok(all) => all
            .into_iter()
            .for_each(|part| frame(cid, &ChatWire::Part(part))),
        Err(_) => pcp::log("chat: an envelope too large for a channel was not sent"),
    }
}

/// THE DIRECT ROUTE of a message (`carrier::route` chose it): its envelope
/// to every verified channel of every account it goes to, and ten seconds
/// for each account to acknowledge it.
pub fn carry(out: &OutRow) {
    for account in &out.to {
        for cid in verified(*account) {
            send_mail(&cid, &out.bytes);
        }
    }
    let id = out.id;
    pcp::spawn(async move {
        let _ = host::sleep(ACK_MS as u32).await;
        let Ok(keyring) = keyring() else {
            return Ok(());
        };
        let _guard = lock().await;
        engine::unacked(&keyring, &id).await
    });
}

/// What this device took (sent, or received from somebody else) goes to
/// the user's other devices that are open, as it is.
pub fn push_own(bytes: &[u8]) {
    let me = with(|core| core.me);
    for cid in verified(me) {
        send_mail(&cid, bytes);
    }
}

/// State entries as frames: at most 64 to a frame, and within a frame's bytes.
fn state_frames(entries: &[Entry]) -> Vec<ChatWire> {
    let mut frames = Vec::new();
    let (mut some, mut size) = (Vec::new(), 0usize);
    for entry in entries {
        let weight = entry.key.len() + entry.value.len() + 64;
        if !some.is_empty() && (some.len() >= wire::MAX_FRAME_ENTRIES || size + weight > 15_000) {
            frames.push(ChatWire::State(StateEntries {
                entries: std::mem::take(&mut some),
            }));
            size = 0;
        }
        size += weight;
        some.push(entry.clone());
    }
    if !some.is_empty() {
        frames.push(ChatWire::State(StateEntries { entries: some }));
    }
    frames
}

/// State entries written here go to the user's other open devices at once.
pub fn push_state(entries: &[Entry]) {
    let me = with(|core| core.me);
    let own = verified(me);
    if own.is_empty() {
        return;
    }
    for message in state_frames(entries) {
        for cid in &own {
            frame(cid, &message);
        }
    }
}

/// `typing(conv, on)`: to the verified channels of the conversation's other members.
pub fn typing(conv: &Id, on: bool) {
    let others: Vec<Account> = with(|core| match core.groups.get(conv) {
        Some(group) if group.is_member(core.me) => group
            .members()
            .iter()
            .copied()
            .filter(|account| *account != core.me)
            .collect(),
        Some(_) => Vec::new(),
        None => core
            .convs
            .get(conv)
            .filter(|row| !row.request && row.peer != core.me)
            .map(|row| vec![row.peer])
            .unwrap_or_default(),
    });
    for account in others {
        for cid in verified(account) {
            frame(&cid, &ChatWire::Typing(wire::Typing { conv: *conv, on }));
        }
    }
}

// --------------------------------------------------------- introductions

/// Seals one introduction for `account` and hands it to the introducer:
/// the dock's (to `instance`; "": every instance of the account), or the
/// chain's signal where `chain`. How many bytes it was.
async fn send_intro(
    keyring: &Keyring,
    account: Account,
    instance: &str,
    chain: bool,
    to_device: Option<Id>,
    cid: Cid,
    what: IntroWhat,
) -> Result<usize> {
    let (mine, device) = (keyring.me, with(|core| core.device));
    let me = mine.account;
    let pin = if account == me {
        Some(mine)
    } else {
        with(|core| core.pin(account))
    };
    let pin = pin.ok_or_else(|| Error::new("no key is pinned for that account"))?;
    let body = Body::Intro(Intro {
        from_device: device,
        to_device,
        cid,
        what,
    });
    let message = Message {
        id: rand::bytes::<16>()?,
        conv: conv::dm(me, account),
        sent_ms: pcp::now_ms(),
        body,
    };
    let (mut sealed, what) = seal::seal(
        &mine,
        &[pin],
        &message,
        &rand::bytes::<64>()?,
        Kind::Intro,
        true,
    )
    .map_err(|_| Error::new("the introduction could not be sealed"))?;
    sealed.sig = keyring.sign(&what).await?;
    let bytes = schema::pack(&ChatWire::Intro(sealed))
        .map_err(|_| Error::new("the introduction is too large"))?;
    let size = bytes.len();
    if chain {
        let datas = if size <= wire::MAX_SIGNAL {
            vec![bytes]
        } else {
            let all = parts::split(&bytes, wire::SIGNAL_PART_BYTES)
                .map_err(|_| Error::new("the introduction is too large for the chain's signal"))?;
            all.into_iter()
                .map(|part| schema::pack(&ChatWire::Part(part)))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| Error::new("the introduction is too large for the chain's signal"))?
        };
        with(|core| core.signals.push((account, datas)));
        engine::want_sync();
    } else {
        peer_out(account, instance, bytes)?;
    }
    Ok(size)
}

/// A SEALED ENVELOPE (an introduction, a call's signal) through the dock's
/// introducer, to `instance` of `account` ("": every instance of it).
/// ONE WITH MANY CANDIDATES (a machine with several interfaces; a server's
/// candidates; a call's description of sound and pictures) is larger than
/// the introducer passes at once. It is NOT dropped and nothing is cut out
/// of it: it goes as the schema's `part`s, each within what the introducer
/// passes, and the other side puts them together and opens the whole as the
/// sealed, signed envelope it is (`peer_part`).
pub(crate) fn peer_out(account: Account, instance: &str, bytes: Vec<u8>) -> Result<()> {
    if bytes.len() <= wire::MAX_PEER {
        emit().peer_send(name(account), instance.to_string(), bytes);
        return Ok(());
    }
    let all = parts::split(&bytes, wire::PEER_PART_BYTES)
        .map_err(|_| Error::new("that is too large for the introducer"))?;
    let packed = all
        .into_iter()
        .map(|part| schema::pack(&ChatWire::Part(part)))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| Error::new("that is too large for the introducer"))?;
    for part in packed {
        emit().peer_send(name(account), instance.to_string(), part);
    }
    Ok(())
}

/// The verified channels to `account`: to that one device of it, or to all.
pub(crate) fn channels_to(account: Account, device: Option<Id>) -> Vec<Cid> {
    d(|direct| {
        direct
            .sessions
            .iter()
            .filter(|(_, session)| {
                session.account == account
                    && session.stage == Stage::Verified
                    && device.is_none_or(|device| session.device == device)
            })
            .map(|(cid, _)| *cid)
            .collect()
    })
}

/// One packed envelope, at most a frame, over a verified channel.
pub(crate) fn send_whole(cid: &Cid, bytes: &[u8]) {
    emit().rtc_send(hex(cid), bytes.to_vec());
}

/// Whether the dock's introducer is there.
pub(crate) fn introducer_up() -> bool {
    d(|direct| direct.up == Some(true))
}

fn count_out(account: Account, cid: Option<&Cid>, bytes: usize) {
    d(
        |direct| match cid.and_then(|cid| direct.sessions.get_mut(cid)) {
            Some(session) => session.intro_out += bytes as u32,
            None => direct.loose.entry(account).or_default().0 += bytes as u32,
        },
    );
}

/// Connections that never were verified are given up.
fn sweep(now: u64) {
    let stale: Vec<Cid> = d(|direct| {
        direct
            .sessions
            .iter()
            .filter(|(_, session)| {
                session.stage != Stage::Verified && now.saturating_sub(session.at_ms) > SESSION_MS
            })
            .map(|(cid, _)| *cid)
            .collect()
    });
    for cid in stale {
        d(|direct| direct.sessions.remove(&cid));
        emit().rtc_close(hex(&cid));
    }
}

/// The page says whether the introducer can be reached (it is in the dock
/// and somebody is signed in). IT IS SAID BY A PAGE THAT JUST STARTED: the
/// connections of the page before it went with that page, so none is kept.
pub async fn intro_state(up: bool) -> Result<()> {
    let old: Vec<Cid> = d(|direct| {
        direct.up = Some(up);
        direct.announced = false;
        direct.helloed.clear();
        std::mem::take(&mut direct.sessions).into_keys().collect()
    });
    for cid in &old {
        emit().rtc_close(hex(cid));
    }
    if let Ok(keyring) = keyring() {
        let _guard = lock().await;
        fall_back(&keyring, None).await?;
        // (A call's connections were that page's too: the call is over here, and the others are told.)
        calls::page_started(&keyring).await?;
    }
    engine::status_changed();
    changed(&[0; 16]);
    announce().await
}

/// What was on its way over channels that are gone goes by the mailbox
/// (`account`: only what went to that account; none: everything).
async fn fall_back(keyring: &Keyring, account: Option<Account>) -> Result<()> {
    let ids: Vec<Id> = with(|core| {
        core.outbox
            .values()
            .filter(|out| {
                out.state == code::DIRECT && account.is_none_or(|account| out.to.contains(&account))
            })
            .map(|out| out.id)
            .collect()
    });
    for id in ids {
        engine::unacked(keyring, &id).await?;
    }
    Ok(())
}

/// THE USER'S OWN OTHER DEVICES are said hello to, once the introducer is
/// up and Chat is open: one sealed `Hello` to the
/// user's own account, which reaches every other dock it is open in. (Not
/// by the chain's signal: a transaction at every start is not worth it.)
pub async fn announce() -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    if with(|core| core.my_version()) == 0
        || d(|direct| direct.up != Some(true) || std::mem::replace(&mut direct.announced, true))
    {
        return Ok(());
    }
    let me = with(|core| core.me);
    let _guard = lock().await;
    match send_intro(&keyring, me, "", false, None, [0; 8], IntroWhat::Hello).await {
        Ok(size) => count_out(me, None, size),
        Err(error) => pcp::log(&format!(
            "chat: this account's other devices were not said hello to: {error}"
        )),
    }
    Ok(())
}

/// A CHANNEL TO THESE ACCOUNTS IS WANTED (a conversation with them was
/// opened, a message is being sent to them, or the page says they are
/// here): each that the user knows, has no connection and was not said
/// hello to lately is sent one `Hello`. `spend`: a message is being sent,
/// so where the introducer is the chain's signal the hello may ride in
/// that transaction; otherwise the fallback sends nothing.
pub async fn want(accounts: &[Account], spend: bool) -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let Some(up) = d(|direct| direct.up) else {
        return Ok(());
    };
    if (!up && !spend) || with(|core| core.my_version()) == 0 {
        return Ok(());
    }
    let now = pcp::now_ms();
    sweep(now);
    let me = with(|core| core.me);
    let known: Vec<Account> = with(|core| {
        accounts
            .iter()
            .copied()
            .filter(|account| *account != me && core.known(*account))
            .collect()
    });
    let targets: Vec<Account> = d(|direct| {
        let room = MAX_SESSIONS.saturating_sub(direct.sessions.len());
        known
            .into_iter()
            .filter(|account| {
                !direct
                    .sessions
                    .values()
                    .any(|session| session.account == *account)
            })
            .filter(|account| {
                direct
                    .helloed
                    .get(account)
                    .is_none_or(|at| now.saturating_sub(*at) >= HELLO_EVERY_MS)
            })
            .take(room)
            .collect()
    });
    if targets.is_empty() {
        return Ok(());
    }
    let _guard = lock().await;
    let keyless = engine::pin_missing(&keyring, &targets).await?;
    for account in targets
        .into_iter()
        .filter(|account| !keyless.contains(account))
    {
        d(|direct| direct.helloed.insert(account, now));
        match send_intro(&keyring, account, "", !up, None, [0; 8], IntroWhat::Hello).await {
            Ok(size) => count_out(account, None, size),
            Err(error) => pcp::log(&format!(
                "chat: {} was not said hello to: {error}",
                name(account)
            )),
        }
    }
    Ok(())
}

/// What the page learned of who is here (`dock.peer.isPresent`, or a send
/// that found nobody). Those that are here are said hello to.
pub async fn presence(said: Vec<(Account, bool)>) -> Result<()> {
    let now = pcp::now_ms();
    let moved = d(|direct| {
        let mut moved = false;
        for (account, online) in &said {
            moved |= direct
                .present
                .insert(*account, (*online, now))
                .is_none_or(|(was, _)| was != *online);
        }
        moved
    });
    if moved {
        changed(&[0; 16]);
    }
    let here: Vec<Account> = said
        .into_iter()
        .filter(|(_, online)| *online)
        .map(|(account, _)| account)
        .collect();
    want(&here, false).await?;
    // (And this account's other devices, where a connection to one ended since they were last said hello to.)
    announce().await
}

/// An introduction of the chain's signal: whole, or one part of one.
pub async fn signal_in(from: Account, data: &[u8]) -> Result<()> {
    match schema::open(Carrier::Signal, data) {
        Ok((ChatWire::Intro(sealed), _)) => {
            intro_in(
                from,
                "",
                sealed,
                Kind::Intro.of(schema::version_of(data)),
                data.len(),
                true,
            )
            .await
        }
        Ok((ChatWire::Part(part), _)) => {
            let whole = d(|direct| {
                direct
                    .signal_parts
                    .entry(from)
                    .or_insert_with(|| Assembler::new(2))
                    .push(part)
            });
            let Ok(Some(whole)) = whole else {
                return Ok(());
            };
            match ChatWire::open_with_id(&whole) {
                Ok((ChatWire::Intro(sealed), None)) if whole.len() <= wire::MAX_FRAME => {
                    intro_in(
                        from,
                        "",
                        sealed,
                        Kind::Intro.of(schema::version_of(&whole)),
                        whole.len(),
                        true,
                    )
                    .await
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// A PIECE OF AN INTRODUCTION through the dock's introducer, from
/// `instance` of `from` (the node's words). Pieces are kept only for the
/// user's own account and accounts the user knows, by where they came
/// from; what they make is taken only if it is an `intro` envelope no
/// larger than a frame, and then it is an introduction like any other:
/// nothing in it is acted on before its signature verifies.
pub async fn peer_part(from: Account, instance: &str, part: wire::Part) -> Result<()> {
    if keyring().is_err() || !with(|core| from == core.me || core.known(from)) {
        return Ok(());
    }
    let whole = d(|direct| {
        let key = (from, instance.to_string());
        if direct.peer_parts.len() >= MAX_PART_SENDERS && !direct.peer_parts.contains_key(&key) {
            direct.peer_parts.clear();
        }
        direct
            .peer_parts
            .entry(key)
            .or_insert_with(|| Assembler::new(2))
            .push(part)
    });
    let Ok(Some(whole)) = whole else {
        return Ok(());
    };
    if whole.len() > wire::MAX_FRAME {
        return Ok(());
    }
    let via = || calls::Via::Peer(instance.to_string());
    match ChatWire::open_with_id(&whole) {
        Ok((ChatWire::Intro(sealed), None)) => {
            intro_in(
                from,
                instance,
                sealed,
                Kind::Intro.of(schema::version_of(&whole)),
                whole.len(),
                false,
            )
            .await
        }
        // (A call's offer or answer: sealed and signed as a whole, like an introduction.)
        Ok((ChatWire::CallOffer(sealed), None)) => {
            calls::signal_in(
                from,
                via(),
                sealed,
                Kind::CallOffer.of(schema::version_of(&whole)),
            )
            .await
        }
        Ok((ChatWire::CallAnswer(sealed), None)) => {
            calls::signal_in(
                from,
                via(),
                sealed,
                Kind::CallAnswer.of(schema::version_of(&whole)),
            )
            .await
        }
        Ok((ChatWire::Call(sealed), None)) => {
            calls::signal_in(
                from,
                via(),
                sealed,
                Kind::Call.of(schema::version_of(&whole)),
            )
            .await
        }
        _ => Ok(()),
    }
}

/// AN INTRODUCTION ARRIVED, said by its carrier to be from `from` (the
/// node's word through the dock; the chain's for a signal). Nothing in it
/// is acted on before: it is from the user's own account or one the user
/// knows; its signature verifies under that account's PINNED key; it opens
/// with this account's key; it is of the conversation of the two; it is
/// fresh, not seen before, and for this device.
pub async fn intro_in(
    from: Account,
    instance: &str,
    sealed: Sealed,
    kind: Kind,
    size: usize,
    chain: bool,
) -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    let (me, device) = with(|core| (core.me, core.device));
    if sealed.from != from || sealed.suite != wire::SUITE_ROOTS {
        return Ok(());
    }
    if from != me && !with(|core| core.known(from)) {
        // A stranger learns nothing, not even that somebody is here.
        return Ok(());
    }
    if !engine::pin_missing(&keyring, &[from]).await?.is_empty() {
        return Ok(());
    }
    // The signature first, under the pinned keys (the sender's roots are read again, once, where it names
    // another version of them); only then is the vault asked for this account's slot.
    let slot = match engine::check_again(&keyring, &sealed, kind).await? {
        Ok(slot) => slot,
        Err(reject) => {
            pcp::log(&format!(
                "chat: an introduction said to be of {} was dropped: {reject:?}",
                name(from)
            ));
            return Ok(());
        }
    };
    let secret = keyring.secret(&slot).await?;
    let message = match engine::finish(&sealed, &slot, &secret) {
        Received::Accepted(message) => message,
        other => {
            pcp::log(&format!(
                "chat: an introduction said to be of {} was dropped: {other:?}",
                name(from)
            ));
            return Ok(());
        }
    };
    let Body::Intro(intro) = message.body else {
        return Ok(());
    };
    let now = pcp::now_ms();
    if now.abs_diff(message.sent_ms) > INTRO_FRESH_MS
        || intro.from_device == device
        || intro.to_device.is_some_and(|to| to != device)
    {
        return Ok(());
    }
    let replay = d(|direct| {
        if direct.seen.contains(&message.id) {
            return true;
        }
        direct.seen.push_back(message.id);
        if direct.seen.len() > 128 {
            direct.seen.pop_front();
        }
        false
    });
    if replay {
        return Ok(());
    }
    sweep(now);
    let theirs = intro.from_device;
    let existing: Option<(Cid, Stage, u64)> = d(|direct| {
        direct
            .sessions
            .iter()
            .find(|(_, session)| session.account == from && session.device == theirs)
            .map(|(cid, session)| (*cid, session.stage, session.at_ms))
    });
    d(
        |direct| match existing.and_then(|(cid, _, _)| direct.sessions.get_mut(&cid)) {
            Some(session) => session.intro_in += size as u32,
            None => direct.loose.entry(from).or_default().1 += size as u32,
        },
    );
    match intro.what {
        IntroWhat::Hello => {
            if from != me {
                d(|direct| direct.present.insert(from, (true, now)));
            }
            match existing {
                // A hello to everybody from a device there is a connection to, verified or still being made:
                // its page started again (it says hello to everybody once at each start, and to an account at
                // most once in `HELLO_EVERY_MS`), and whatever there was went with the page before it.
                Some((cid, _, _)) if intro.to_device.is_none() => {
                    drop_session(&keyring, &cid).await?
                }
                // One addressed here is the answer to this device's own hello: the connection being made
                // stands, unless it has stood for a while without getting anywhere.
                Some((cid, stage, at))
                    if stage != Stage::Verified && now.saturating_sub(at) > STALE_MS =>
                {
                    drop_session(&keyring, &cid).await?
                }
                Some(_) => return Ok(()),
                None => {}
            }
            if d(|direct| direct.sessions.len()) >= MAX_SESSIONS {
                return Ok(());
            }
            if device < theirs {
                // THE LOWER DEVICE ID OFFERS.
                let cid = rand::bytes::<8>()?;
                open_session(cid, from, theirs, instance, chain, Stage::Offering, now);
                emit().rtc_offer(hex(&cid), name(from), hex(&theirs));
            } else if intro.to_device.is_none() {
                // It offers: it is told that this device is here, and which it is.
                match send_intro(
                    &keyring,
                    from,
                    instance,
                    chain,
                    Some(theirs),
                    [0; 8],
                    IntroWhat::Hello,
                )
                .await
                {
                    Ok(size) => count_out(from, None, size),
                    Err(error) => pcp::log(&format!("chat: a hello was not answered: {error}")),
                }
            }
        }
        IntroWhat::Offer(Sdp { sdp }) => {
            // Only the device with the lower id offers, and to this device by name.
            if intro.to_device != Some(device) || theirs >= device || intro.cid == [0; 8] {
                return Ok(());
            }
            if let Some((cid, _, _)) = existing {
                drop_session(&keyring, &cid).await?;
            }
            if d(|direct| {
                direct.sessions.len() >= MAX_SESSIONS || direct.sessions.contains_key(&intro.cid)
            }) {
                return Ok(());
            }
            open_session(
                intro.cid,
                from,
                theirs,
                instance,
                chain,
                Stage::Answering,
                now,
            );
            emit().rtc_answer(hex(&intro.cid), name(from), hex(&theirs), sdp);
        }
        IntroWhat::Answer(Sdp { sdp }) => {
            let ours = d(|direct| {
                let session = direct.sessions.get_mut(&intro.cid).filter(|session| {
                    session.account == from
                        && session.device == theirs
                        && session.stage == Stage::Offered
                })?;
                session.stage = Stage::Answered;
                Some(())
            });
            if ours.is_some() {
                emit().rtc_accept(hex(&intro.cid), sdp);
            }
        }
        IntroWhat::Bye => {
            if let Some((cid, _, _)) = existing {
                drop_session(&keyring, &cid).await?;
            }
        }
    }
    Ok(())
}

fn open_session(
    cid: Cid,
    account: Account,
    device: Id,
    instance: &str,
    chain: bool,
    stage: Stage,
    now: u64,
) {
    d(|direct| {
        let (out, heard) = direct.loose.remove(&account).unwrap_or_default();
        let first = u64::from_le_bytes(cid).max(1);
        direct.sessions.insert(
            cid,
            Session {
                account,
                device,
                instance: instance.to_string(),
                chain,
                stage,
                at_ms: now,
                verified_ms: 0,
                mine: None,
                theirs: None,
                parts: Assembler::new(4),
                pairing: Pairing::new(first),
                collector: Collector::new(),
                collecting: None,
                queue: VecDeque::new(),
                intro_out: out,
                intro_in: heard,
            },
        );
    });
}

/// A connection is over: the page closes it, what was on its way over it
/// goes by the mailbox, and the lists say who is (not) connected. Under the lock.
async fn drop_session(keyring: &Keyring, cid: &Cid) -> Result<()> {
    let Some(session) = d(|direct| direct.sessions.remove(cid)) else {
        return Ok(());
    };
    emit().rtc_close(hex(cid));
    gone(keyring, session.account, session.stage == Stage::Verified).await
}

async fn gone(keyring: &Keyring, account: Account, was_verified: bool) -> Result<()> {
    if was_verified {
        if !routable(&[account]) {
            fall_back(keyring, Some(account)).await?;
        }
        let me = with(|core| core.me);
        changed(&[0; 16]);
        changed(&conv::dm(me, account));
    }
    Ok(())
}

// ------------------------------------------------- what the page reports

/// The offer or the answer the page made for `cid`, with its candidates.
pub async fn rtc_local(cid: &str, sdp: String) -> Result<()> {
    let cid = cid_of(cid)?;
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    let Some((account, device, instance, chain, stage)) = d(|direct| {
        direct.sessions.get(&cid).map(|session| {
            (
                session.account,
                session.device,
                session.instance.clone(),
                session.chain,
                session.stage,
            )
        })
    }) else {
        return Ok(());
    };
    let (what, next) = match stage {
        Stage::Offering => (IntroWhat::Offer(Sdp { sdp }), Stage::Offered),
        Stage::Answering => (IntroWhat::Answer(Sdp { sdp }), Stage::Answered),
        _ => return Ok(()),
    };
    match send_intro(&keyring, account, &instance, chain, Some(device), cid, what).await {
        Ok(size) => {
            d(|direct| {
                direct
                    .sessions
                    .get_mut(&cid)
                    .map(|session| session.stage = next)
            });
            count_out(account, Some(&cid), size);
            Ok(())
        }
        Err(error) => {
            pcp::log(&format!(
                "chat: a connection to {} was given up: {error}",
                name(account)
            ));
            drop_session(&keyring, &cid).await
        }
    }
}

/// The data channel of `cid` is open: this side's `hello`, which names the
/// two DTLS fingerprints the page read from the descriptions it applied.
pub async fn rtc_open(cid: &str, fp_local: Vec<u8>, fp_remote: Vec<u8>) -> Result<()> {
    let cid = cid_of(cid)?;
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    let ready = d(|direct| {
        direct
            .sessions
            .get(&cid)
            .is_some_and(|session| matches!(session.stage, Stage::Offered | Stage::Answered))
    });
    let (Ok(fp_local), Ok(fp_remote), true) = (
        <[u8; 32]>::try_from(fp_local),
        <[u8; 32]>::try_from(fp_remote),
        ready,
    ) else {
        return drop_session(&keyring, &cid).await;
    };
    let device = with(|core| core.device);
    let (mut signed, what) = hello::make_hello(
        keyring.me.account,
        keyring.me.version,
        device,
        rand::bytes::<32>()?,
        fp_local,
        fp_remote,
    );
    signed.sig = keyring.sign(&what).await?;
    d(|direct| {
        if let Some(session) = direct.sessions.get_mut(&cid) {
            session.mine = Some(signed.hello.clone());
            session.stage = Stage::Hello;
        }
    });
    frame(&cid, &ChatWire::Hello(signed));
    Ok(())
}

pub async fn rtc_closed(cid: &str) -> Result<()> {
    let cid = cid_of(cid)?;
    let Some(session) = d(|direct| direct.sessions.remove(&cid)) else {
        return Ok(());
    };
    if session.account == with(|core| core.me) {
        // A connection to this account's other device ended on its own (it was not replaced by that device's
        // hello): the account's devices are said hello to again at the page's next turn (`presence`).
        d(|direct| direct.announced = false);
    }
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    gone(&keyring, session.account, session.stage == Stage::Verified).await
}

/// One frame of the channel `cid`.
pub async fn rtc_frame(cid: &str, bytes: Vec<u8>) -> Result<()> {
    let cid = cid_of(cid)?;
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    let _guard = lock().await;
    match d(|direct| direct.sessions.get(&cid).map(|session| session.stage)) {
        Some(Stage::Hello) => handshake(&keyring, &cid, &bytes).await,
        Some(Stage::Verified) => channel(&keyring, &cid, &bytes).await,
        // No such connection, or one whose channel the page never said was open.
        _ => Ok(()),
    }
}

/// BEFORE THE CHANNEL IS VERIFIED: `hello` and `proof`, and nothing else.
async fn handshake(keyring: &Keyring, cid: &Cid, bytes: &[u8]) -> Result<()> {
    let Some((account, device, mine, theirs)) = d(|direct| {
        direct.sessions.get(cid).and_then(|session| {
            Some((
                session.account,
                session.device,
                session.mine.clone()?,
                session.theirs.clone(),
            ))
        })
    }) else {
        return Ok(());
    };
    let refuse = |why: String| {
        pcp::log(&format!(
            "chat: the channel to {} was not verified and is closed: {why}",
            name(account)
        ));
    };
    match schema::open(Carrier::Handshake, bytes) {
        Ok((ChatWire::Hello(signed), None)) => {
            if theirs.is_some() {
                return Ok(());
            }
            if signed.hello.device != device {
                refuse(
                    "its hello is of another device than the one that was introduced".to_string(),
                );
                return drop_session(keyring, cid).await;
            }
            // (A version of its roots this device has not pinned yet: the chain's are read, once.)
            if with(|core| core.pin_at(account, signed.hello.version).is_none()) {
                if let Some(row) = engine::chain_keys(&[account]).await?.remove(0) {
                    engine::take_row(keyring, account, &row).await?;
                }
            }
            let Some(pin) = with(|core| core.pin_at(account, signed.hello.version)) else {
                refuse("its hello names a key that is not pinned".to_string());
                return drop_session(keyring, cid).await;
            };
            if let Err(error) = hello::verify_hello(&mine, &signed, &pin) {
                refuse(format!("{error:?}"));
                return drop_session(keyring, cid).await;
            }
            let proof = wire::Proof {
                sig: keyring
                    .sign(&hello::make_proof(&mine, &signed.hello))
                    .await?,
            };
            d(|direct| {
                direct
                    .sessions
                    .get_mut(cid)
                    .map(|session| session.theirs = Some(signed.hello))
            });
            frame(cid, &ChatWire::Proof(proof));
            Ok(())
        }
        Ok((ChatWire::Proof(proof), None)) => {
            let ok = theirs.as_ref().and_then(|theirs| {
                with(|core| core.pin_at(account, theirs.version))
                    .map(|pin| hello::verify_proof(&mine, theirs, &proof, &pin))
            });
            match ok {
                Some(Ok(())) => now_verified(keyring, cid, account).await,
                other => {
                    refuse(format!("its proof: {other:?}"));
                    drop_session(keyring, cid).await
                }
            }
        }
        // Anything else before the proof is not looked at.
        _ => Ok(()),
    }
}

async fn now_verified(keyring: &Keyring, cid: &Cid, account: Account) -> Result<()> {
    let now = pcp::now_ms();
    let me = with(|core| core.me);
    d(|direct| {
        if let Some(session) = direct.sessions.get_mut(cid) {
            session.stage = Stage::Verified;
            session.verified_ms = now;
            if account == me {
                session.queue.push_back(Space {
                    kind: wire::SPACE_CONVS,
                    conv: [0; 16],
                });
            }
        }
    });
    changed(&[0; 16]);
    changed(&conv::dm(me, account));
    if account == me {
        // TWO DEVICES OF ONE ACCOUNT: each asks the other for what it lacks.
        pump(keyring, cid).await
    } else {
        engine::offer_waiting(keyring).await?;
        engine::receipts_over(keyring, account).await
    }
}

/// A frame of a verified channel.
async fn channel(keyring: &Keyring, cid: &Cid, bytes: &[u8]) -> Result<()> {
    let Some((account, device)) = d(|direct| {
        direct
            .sessions
            .get(cid)
            .map(|session| (session.account, session.device))
    }) else {
        return Ok(());
    };
    let me = with(|core| core.me);
    let own = account == me;
    let (message, call) = match schema::open(Carrier::Channel, bytes) {
        Ok(opened) => opened,
        Err(refused) => {
            pcp::log(&format!(
                "chat: a frame of {} was dropped: {refused:?}",
                name(account)
            ));
            return Ok(());
        }
    };
    if call.is_some() {
        // The calls are the reconciliation of one account's devices.
        return if own {
            called(keyring, cid, device, bytes).await
        } else {
            Ok(())
        };
    }
    match message {
        ChatWire::Mail(_) => mail(keyring, cid, account, bytes, Carrier::Channel).await,
        ChatWire::Part(part) => match d(|direct| {
            direct
                .sessions
                .get_mut(cid)
                .map(|session| session.parts.push(part))
        }) {
            Some(Ok(Some(whole))) => mail(keyring, cid, account, &whole, Carrier::Parts).await,
            _ => Ok(()),
        },
        ChatWire::Ack(ack) if !own => {
            for id in &ack.ids {
                engine::acked(keyring, id, account).await?;
            }
            Ok(())
        }
        ChatWire::Typing(typing) if !own => {
            let member = with(|core| match core.groups.get(&typing.conv) {
                Some(group) => group.is_member(account) && group.is_member(me),
                None => {
                    typing.conv == conv::dm(me, account)
                        && core.convs.get(&typing.conv).is_some_and(|row| !row.request)
                }
            });
            if member {
                emit().typing(hex(&typing.conv), name(account), typing.on);
            }
            Ok(())
        }
        ChatWire::Have(have) if own => have_frame(keyring, cid, have).await,
        ChatWire::State(entries) if own => engine::merge_state(keyring, &entries.entries).await,
        // A CALL'S SIGNAL: sealed and signed as it is through the introducer (one form on every carrier), from
        // the account this channel is verified to be of.
        ChatWire::CallOffer(sealed) if !own => {
            calls::signal_in(
                account,
                calls::Via::Channel,
                sealed,
                Kind::CallOffer.of(schema::version_of(bytes)),
            )
            .await
        }
        ChatWire::CallAnswer(sealed) if !own => {
            calls::signal_in(
                account,
                calls::Via::Channel,
                sealed,
                Kind::CallAnswer.of(schema::version_of(bytes)),
            )
            .await
        }
        ChatWire::Call(sealed) => {
            calls::signal_in(
                account,
                calls::Via::Channel,
                sealed,
                Kind::Call.of(schema::version_of(bytes)),
            )
            .await
        }
        _ => Ok(()),
    }
}

/// Mail a verified channel brought: placed like any mail. From another
/// account it is acknowledged ON THE CHANNEL (no receipt, no transaction).
async fn mail(
    keyring: &Keyring,
    cid: &Cid,
    account: Account,
    bytes: &[u8],
    carrier: Carrier,
) -> Result<()> {
    let own = account == with(|core| core.me);
    let source = if own {
        Source::Own
    } else {
        Source::Peer(account)
    };
    let (placed, id) = engine::place_from(keyring, bytes, carrier, source).await?;
    if let Placed::Dropped(why) = placed {
        if why != engine::COPY {
            pcp::log(&format!("chat: mail of a channel was dropped: {why}"));
        }
    }
    let has =
        matches!(placed, Placed::Stored | Placed::Held) || placed == Placed::Dropped(engine::COPY);
    if let (false, true, Some(id)) = (own, has, id) {
        frame(cid, &ChatWire::Ack(wire::Ack { ids: vec![id] }));
    }
    Ok(())
}

// --------------------------------------- two devices of one account: calls

fn ask(cid: &Cid, device: Id, request: &ChatWire) -> Option<u64> {
    let (me, now) = (with(|core| core.me), pcp::now_ms());
    match d(|direct| {
        direct
            .sessions
            .get_mut(cid)
            .map(|session| session.pairing.ask(me, Some(device), request, now))
    }) {
        Some(Ok((id, bytes))) => {
            emit().rtc_send(hex(cid), bytes);
            Some(id)
        }
        _ => None,
    }
}

fn answer(cid: &Cid, device: Id, id: u64, reply: &ChatWire) {
    let now = pcp::now_ms();
    if let Some(Ok(bytes)) = d(|direct| {
        direct
            .sessions
            .get_mut(cid)
            .map(|session| session.pairing.answer(device, id, reply, now))
    }) {
        emit().rtc_send(hex(cid), bytes);
    }
}

/// Asks about the next spaces, a few at a time.
async fn pump(keyring: &Keyring, cid: &Cid) -> Result<()> {
    loop {
        let now = pcp::now_ms();
        let next = d(|direct| {
            let session = direct.sessions.get_mut(cid)?;
            session.pairing.expire(now);
            if session.pairing.waiting() >= SYNC_WINDOW {
                return None;
            }
            Some((session.queue.pop_front()?, session.device))
        });
        let Some((space, device)) = next else {
            return Ok(());
        };
        let mine = own::ids(keyring, space).await?;
        ask(
            cid,
            device,
            &ChatWire::Summary(recon::summary(space, &mine)),
        );
    }
}

/// One half of a call from the other device of this account.
async fn called(keyring: &Keyring, cid: &Cid, device: Id, bytes: &[u8]) -> Result<()> {
    let (me, now) = (with(|core| core.me), pcp::now_ms());
    let Some(heard) = d(|direct| {
        direct
            .sessions
            .get_mut(cid)
            .map(|session| session.pairing.heard(me, device, bytes, now))
    }) else {
        return Ok(());
    };
    match heard {
        // `sync`: "this is what I hold of that space". Answered with what is held here where that differs,
        // and with nothing where it is the same.
        Ok(Heard::Request {
            id,
            request: ChatWire::Summary(summary),
            ..
        }) => {
            let mine = own::ids(keyring, summary.space).await?;
            let listed: &[Id] = if recon::matches(&summary, &mine) {
                &[]
            } else {
                &mine
            };
            let mut frames = recon::have_frames(summary.space, listed).into_iter();
            if let Some(first) = frames.next() {
                answer(cid, device, id, &ChatWire::Have(first));
            }
            // (A list longer than one frame: the rest follows the reply, in order.)
            for more in frames {
                frame(cid, &ChatWire::Have(more));
            }
            Ok(())
        }
        // `fetch`: "send me these". What is held goes as it is (mail, state entries), then the count.
        Ok(Heard::Request {
            id,
            request: ChatWire::Want(want),
            ..
        }) => {
            let (sent, missing) = serve(keyring, cid, &want).await?;
            answer(
                cid,
                device,
                id,
                &ChatWire::Fetched(wire::Fetched {
                    space: want.space,
                    sent,
                    missing,
                }),
            );
            Ok(())
        }
        Ok(Heard::Reply {
            id,
            reply: ChatWire::Have(have),
        }) => {
            d(|direct| {
                direct
                    .sessions
                    .get_mut(cid)
                    .map(|session| session.collecting = Some(id))
            });
            have_frame(keyring, cid, have).await
        }
        Ok(Heard::Reply {
            id,
            reply: ChatWire::Fetched(_),
        }) => {
            d(|direct| {
                direct
                    .sessions
                    .get_mut(cid)
                    .map(|session| session.pairing.close(id))
            });
            pump(keyring, cid).await
        }
        Ok(_) => Ok(()),
        Err(error) => {
            pcp::log(&format!(
                "chat: a call's half from this account's other device was dropped: {error:?}"
            ));
            Ok(())
        }
    }
}

/// A frame of the list the other device holds; with its last, what this
/// device lacks is asked for.
async fn have_frame(keyring: &Keyring, cid: &Cid, have: wire::Have) -> Result<()> {
    let whole = d(|direct| {
        let session = direct.sessions.get_mut(cid)?;
        session.collecting?;
        match session.collector.push(have) {
            Ok(Some(whole)) => {
                if let Some(id) = session.collecting.take() {
                    session.pairing.close(id);
                }
                Some((whole, session.device))
            }
            Ok(None) => None,
            Err(_) => {
                session.collecting = None;
                None
            }
        }
    });
    let Some(((space, theirs), device)) = whole else {
        return Ok(());
    };
    if space.kind == wire::SPACE_CONVS {
        // Every conversation either device has is asked about.
        let spaces = own::spaces(&theirs);
        d(|direct| {
            direct
                .sessions
                .get_mut(cid)
                .map(|session| session.queue.extend(spaces))
        });
    } else {
        let lacking = own::lacking(keyring, space, &theirs).await?;
        for want in recon::want_frames(space, &lacking) {
            ask(cid, device, &ChatWire::Want(want));
        }
    }
    pump(keyring, cid).await
}

/// Sends what of `want` is held here. How many were sent, and how many are not here.
async fn serve(keyring: &Keyring, cid: &Cid, want: &wire::Want) -> Result<(u32, u32)> {
    let (mut sent, mut missing) = (0, 0);
    match want.space.kind {
        wire::SPACE_MESSAGES => {
            for id in &want.ids {
                match own::envelope(keyring, &want.space.conv, id).await? {
                    Some(bytes) => {
                        send_mail(cid, &bytes);
                        sent += 1;
                    }
                    None => missing += 1,
                }
            }
        }
        wire::SPACE_STATE => {
            let entries: Vec<Entry> = with(|core| {
                core.state.as_ref().map(|state| {
                    want.ids
                        .iter()
                        .filter_map(|digest| state.entry(digest).cloned())
                        .collect()
                })
            })
            .unwrap_or_default();
            sent = entries.len() as u32;
            missing = want.ids.len() as u32 - sent;
            for message in state_frames(&entries) {
                frame(cid, &message);
            }
        }
        wire::SPACE_GROUPS => {
            for id in &want.ids {
                match own::group_mails(keyring, id).await? {
                    Some(mails) => {
                        mails.iter().for_each(|bytes| send_mail(cid, bytes));
                        sent += 1;
                    }
                    None => missing += 1,
                }
            }
        }
        _ => missing = want.ids.len() as u32,
    }
    Ok((sent, missing))
}
