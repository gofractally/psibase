//! CALLS: sound and pictures between two devices, and between up to four
//! accounts as a mesh. The page owns what only a browser has (the
//! microphone and camera, an RTCPeerConnection for each pair, the elements
//! that play); everything else is here: who rings whom, what a call's
//! state is on this device, and WHETHER A CONNECTION IS THE ONE BOTH
//! ACCOUNTS SIGNED (`chat_core::call` says exactly how).
//!
//! A CONNECTION OF ITS OWN FOR EACH PAIR OF A CALL (a "leg"), not the data
//! channel's connection renegotiated: a call rings on every device of the
//! account called and is answered on ONE, which need not be a device there
//! is a channel to; its fingerprints are signed in the call's own offer and
//! answer; and hanging up closes it without touching what carries messages.
//!
//! EVERY SIGNAL IS ONE SEALED, SIGNED ENVELOPE (`call-offer`, `call-answer`,
//! `call`), the same on every carrier:
//!   - to ONE DEVICE (an answer, ringing, a decline, a hang-up, what is
//!     being sent, who else is in the call): over the verified data channel
//!     to that device where there is one, else through the dock's
//!     introducer to its instance;
//!   - to AN ACCOUNT (the offer: every device of it rings; "it was taken on
//!     this device" to one's own account; the caller giving up): over every
//!     verified channel to it AND through the introducer to the account,
//!     because a device with no channel must ring too. A device that gets
//!     both drops the second by its id.
//! Neither costs a transaction. Where there is neither a channel nor the
//! introducer (the page is not in the dock) no call can be placed: the
//! chain's signal is not used for calls.
//!
//! RINGING. The offer goes to the ACCOUNT. Each device of it that is open
//! rings and says `Ringing`. The device the person accepts on answers
//! (`call-answer`, to the calling device) and tells its own account
//! `Taken`: the others stop and say "answered on another device". A
//! decline on one device is a decline of the account: it tells the caller
//! `Decline` and its own account `Taken { accepted: false }`. The caller
//! giving up (hang-up before an answer, or `RING_MS` without one) tells the
//! account `Hangup`: every device stops ringing and writes "Missed call";
//! each also stops by itself `RING_GRACE_MS` later. A second answer (two
//! devices accepted at once) is told `Hangup(ELSEWHERE)`. A device that is
//! in a call answers another call's offer `Busy`, and the caller's call
//! ends as busy (the other devices of that account are told to stop).
//! The caller's own other devices are never told of the call at all.
//!
//! GLARE: both accounts call each other at once in one conversation of
//! two, or two members of a group call each offer the other a connection.
//! THE OFFER OF THE LOWER ACCOUNT STANDS (`call::my_offer_stands`): the
//! higher account withdraws its own (`Hangup(GLARE)`, which rings nowhere
//! any more and writes no line) and answers the other's AT ONCE, without
//! ringing (both pressed "call"); the lower ignores the other's offer.
//!
//! A GROUP CALL is a mesh of at most `MAX_CALL_PARTIES` accounts. The
//! caller offers to each member. When a connection is verified each end
//! tells the other who else it is connected to (`Roster`), and a device
//! OFFERS to each of those it has no connection with (`join: true`, to
//! that one device, which answers without ringing because it is in the
//! call). So every pair has its own verified connection. Leaving is a
//! `Hangup` to each; a member who did not answer can join later
//! (`call_start` in that conversation joins the call that is on), and the
//! last one left tells the members who are not in it that it is over.
//!
//! WHAT BECAME OF A CALL is written as state (`engine::call_log`), from
//! which its line is drawn on every device of the account.

use crate::direct;
use crate::engine::{self, emit, hex, keyring, lock, name, with};
use crate::keyring::Keyring;
use crate::rand;
use chat_client_api::{self as api, call_reason as reason, call_state};
use chat_core::call::{self, CONNECT_MS, RING_GRACE_MS, RING_MS};
use chat_core::receive::Received;
use chat_core::schema::{self, ChatWire};
use chat_core::seal::{self, Kind};
use chat_core::wire::{
    self, call_end, call_outcome, Account, Body, CallEnd, CallLog, CallMedia, CallParty,
    CallRoster, CallSignal, CallTaken, CallWhat, Message, Sealed, MAX_CALL_PARTIES,
};
use chat_core::{conv, Id};
use psibase_client_plugin::{self as pcp, host, Error, Result};
use std::cell::RefCell;
use std::collections::VecDeque;

pub type LegId = [u8; 8];

/// For how long a group call this device heard of and is not in can be joined.
const JOINABLE_MS: u64 = 4 * 60 * 60_000;

/// How a signal came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Via {
    /// Through the dock's introducer, from that instance (the node's word).
    Peer(String),
    /// Over a verified data channel to the account.
    Channel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The page is making the offer.
    Offering,
    /// The offer was sent: it rings there (or not yet).
    Offered,
    /// An offer that rings HERE: not accepted yet.
    Ringing,
    /// The page is making the answer.
    Answering,
    /// The answer was sent, or taken: the connection is waited for.
    Answered,
    /// The connection stands and is the one both accounts signed.
    Verified,
}

struct Leg {
    id: LegId,
    account: Account,
    /// The one device of the account that is in the call; none: its devices ring.
    device: Option<Id>,
    /// The instance its signals come from through the introducer ("": not known).
    instance: String,
    stage: Stage,
    /// The fingerprint THIS device signed, and the one THE OTHER ACCOUNT signed.
    my_fp: Option<[u8; 32]>,
    their_fp: Option<[u8; 32]>,
    /// The description of an offer that waits for the person, or for the page.
    offer: String,
    /// A device of the account said it rings.
    rang: bool,
    audio: bool,
    video: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    RingingOut,
    RingingIn,
    Connecting,
    Active,
}

struct Call {
    id: Id,
    conv: Id,
    group: bool,
    /// Who called.
    from: Account,
    /// The other account of a conversation of two (0: a group).
    peer: Account,
    outgoing: bool,
    video: bool,
    state: State,
    at_ms: u64,
    active_ms: u64,
    legs: Vec<Leg>,
    audio: bool,
    camera: bool,
}

/// A group call this device heard of and is not in.
struct Known {
    call: Id,
    conv: Id,
    from: Account,
    video: bool,
    party: CallParty,
    instance: String,
    at_ms: u64,
}

#[derive(Default)]
struct Calls {
    current: Option<Call>,
    /// The call that ended last, as it ended.
    last: Option<api::CallInfo>,
    /// The signals taken (a copy is dropped), and the calls that are over here.
    seen: VecDeque<Id>,
    done: VecDeque<Id>,
    joinable: Vec<Known>,
}

thread_local! {
    static CALLS: RefCell<Calls> = RefCell::new(Calls::default());
}

fn c<R>(f: impl FnOnce(&mut Calls) -> R) -> R {
    CALLS.with(|calls| f(&mut calls.borrow_mut()))
}

pub fn leg_of(text: &str) -> Result<LegId> {
    psio::hex::from_hex(text)
        .ok()
        .and_then(|bytes| LegId::try_from(bytes).ok())
        .ok_or_else(|| Error::new("a call's connection is 16 hex digits"))
}

/// Everything is forgotten (Chat was opened anew, or closed). Nothing is said.
pub fn forget() {
    c(|calls| *calls = Calls::default());
}

// ------------------------------------------------------------------ reads

fn info(call: &Call, state: &str, why: &str) -> api::CallInfo {
    let peers: Vec<api::CallPeer> = call
        .legs
        .iter()
        .map(|leg| api::CallPeer {
            account: name(leg.account),
            device: leg.device.map(|device| hex(&device)).unwrap_or_default(),
            leg: hex(&leg.id),
            state: match leg.stage {
                Stage::Offering | Stage::Offered | Stage::Ringing => "ringing",
                Stage::Answering | Stage::Answered => "connecting",
                Stage::Verified => "active",
            }
            .to_string(),
            verified: leg.stage == Stage::Verified,
            audio: leg.audio,
            video: leg.video,
        })
        .collect();
    let joined: Vec<&Leg> = call
        .legs
        .iter()
        .filter(|leg| {
            matches!(
                leg.stage,
                Stage::Answering | Stage::Answered | Stage::Verified
            )
        })
        .collect();
    api::CallInfo {
        call: hex(&call.id),
        conv: hex(&call.conv),
        group: call.group,
        from: name(call.from),
        outgoing: call.outgoing,
        video: call.video,
        state: state.to_string(),
        reason: why.to_string(),
        verified: !joined.is_empty() && joined.iter().all(|leg| leg.stage == Stage::Verified),
        at_ms: call.at_ms,
        active_ms: call.active_ms,
        audio: call.audio,
        camera: call.camera,
        peers,
    }
}

fn word(state: State) -> &'static str {
    match state {
        State::RingingOut => call_state::RINGING_OUT,
        State::RingingIn => call_state::RINGING_IN,
        State::Connecting => call_state::CONNECTING,
        State::Active => call_state::ACTIVE,
    }
}

/// The page is told how the call is now.
fn tell() {
    if let Some(info) = c(|calls| {
        calls
            .current
            .as_ref()
            .map(|call| info(call, word(call.state), ""))
    }) {
        emit().call(info);
    }
}

/// The call on this device, and the one that ended last.
pub fn all() -> Vec<api::CallInfo> {
    c(|calls| {
        calls
            .current
            .as_ref()
            .map(|call| info(call, word(call.state), ""))
            .into_iter()
            .chain(calls.last.clone())
            .collect()
    })
}

/// Whether a group call that this device is not in is on in `conv`, as far as it knows.
pub fn joinable(conv: &Id) -> bool {
    let now = pcp::now_ms();
    c(|calls| {
        calls.current.is_none()
            && calls
                .joinable
                .iter()
                .any(|known| known.conv == *conv && now.saturating_sub(known.at_ms) < JOINABLE_MS)
    })
}

// ---------------------------------------------------------------- sending

/// ONE SIGNAL: sealed to `to` (to this account's own key for its own
/// devices), signed by this account's key in Chat through its vault, and
/// sent: to `device` of it, or (none) to every device.
async fn say(
    keyring: &Keyring,
    to: Account,
    device: Option<Id>,
    instance: &str,
    call: Id,
    of: Id,
    what: CallWhat,
) -> Result<()> {
    let mine = keyring.me;
    let me = mine.account;
    let pin = if to == me {
        Some(mine)
    } else {
        with(|core| core.pin(to))
    }
    .ok_or_else(|| Error::new("no key is pinned for that account"))?;
    let kind = call::kind_of(&what);
    let body = Body::Call(CallSignal {
        call,
        from_device: with(|core| core.device),
        to_device: device,
        what,
    });
    let message = Message {
        id: rand::bytes::<16>()?,
        conv: if to == me { conv::dm(me, me) } else { of },
        sent_ms: pcp::now_ms(),
        body,
    };
    let (mut sealed, to_sign) =
        seal::seal(&mine, &[pin], &message, &rand::bytes::<64>()?, kind, true)
            .map_err(|_| Error::new("the call's signal could not be sealed"))?;
    sealed.sig = keyring.sign(&to_sign).await?;
    let packed = match kind {
        Kind::CallOffer => ChatWire::CallOffer(sealed),
        Kind::CallAnswer => ChatWire::CallAnswer(sealed),
        _ => ChatWire::Call(sealed),
    };
    let bytes =
        schema::pack(&packed).map_err(|_| Error::new("the call's description is too large"))?;
    let channels = direct::channels_to(to, device);
    for cid in &channels {
        direct::send_whole(cid, &bytes);
    }
    // (To an account: through the introducer as well, for its devices there is no channel to.)
    if direct::introducer_up() && (device.is_none() || channels.is_empty()) {
        direct::peer_out(to, instance, bytes)
    } else if channels.is_empty() {
        Err(Error::new(format!(
            "{} cannot be reached from here: a call needs Chat open in the dock",
            name(to)
        )))
    } else {
        Ok(())
    }
}

/// A signal whose loss changes nothing here: what went wrong is noted.
async fn tell_them(
    keyring: &Keyring,
    to: Account,
    device: Option<Id>,
    instance: &str,
    call: Id,
    of: Id,
    what: CallWhat,
) {
    if let Err(error) = say(keyring, to, device, instance, call, of, what).await {
        pcp::log(&format!(
            "chat: a call's signal to {} was not sent: {error}",
            name(to)
        ));
    }
}

fn hangup_of(why: u8) -> CallWhat {
    CallWhat::Hangup(CallEnd { reason: why })
}

// ------------------------------------------------------------------ timers

#[derive(Clone, Copy)]
enum Timer {
    /// This device's call rang for `RING_MS`.
    RingOut,
    /// It rang here for `RING_MS + RING_GRACE_MS`.
    RingIn,
    /// A connection was to stand `CONNECT_MS` after it was accepted.
    Connect(LegId),
}

fn after(ms: u64, call: Id, timer: Timer) {
    pcp::spawn(async move {
        let _ = host::sleep(ms as u32).await;
        let Ok(keyring) = keyring() else {
            return Ok(());
        };
        let _guard = lock().await;
        timed(&keyring, call, timer).await
    });
}

async fn timed(keyring: &Keyring, id: Id, timer: Timer) -> Result<()> {
    let Some(state) = c(|calls| {
        calls
            .current
            .as_ref()
            .filter(|call| call.id == id)
            .map(|call| call.state)
    }) else {
        return Ok(());
    };
    match timer {
        Timer::RingOut => {
            // WHOEVER DID NOT ANSWER IN TIME is told that this device gave up: its devices stop ringing.
            let (unanswered, of): (Vec<(LegId, Account, bool)>, Id) = c(|calls| {
                calls.current.as_ref().map(|call| {
                    (
                        call.legs
                            .iter()
                            .filter(|leg| matches!(leg.stage, Stage::Offering | Stage::Offered))
                            .map(|leg| (leg.id, leg.account, leg.rang))
                            .collect(),
                        call.conv,
                    )
                })
            })
            .unwrap_or_default();
            for (leg, account, _) in &unanswered {
                tell_them(
                    keyring,
                    *account,
                    None,
                    "",
                    id,
                    of,
                    hangup_of(call_end::TIMEOUT),
                )
                .await;
                drop_leg(id, leg);
            }
            if state == State::RingingOut {
                // Nobody answered. Where no device of an account even rang (none is open), the account is told by
                // the mailbox that it missed a call: the one thing of a call that costs a transaction.
                let silent: Vec<Account> = unanswered
                    .iter()
                    .filter(|(_, _, rang)| !rang)
                    .map(|(_, account, _)| *account)
                    .collect();
                let video = c(|calls| calls.current.as_ref().is_some_and(|call| call.video));
                let why = if silent.len() == unanswered.len() && !unanswered.is_empty() {
                    reason::UNREACHABLE
                } else {
                    reason::NO_ANSWER
                };
                if !silent.is_empty() {
                    engine::send_body(
                        keyring,
                        &of,
                        Body::Missed(wire::Missed { call: id, video }),
                        silent,
                        false,
                    )
                    .await?;
                    engine::want_sync();
                }
                over(keyring, why, Some(call_outcome::NO_ANSWER)).await?;
            } else {
                tell();
            }
        }
        Timer::RingIn if state == State::RingingIn => {
            over(keyring, reason::MISSED, Some(call_outcome::MISSED)).await?
        }
        Timer::Connect(leg) => {
            if c(|calls| {
                calls.current.as_ref().is_some_and(|call| {
                    call.legs
                        .iter()
                        .any(|held| held.id == leg && held.stage != Stage::Verified)
                })
            }) {
                leg_gone(keyring, id, leg, Some(call_end::FAILED), reason::FAILED).await?;
            }
        }
        _ => {}
    }
    Ok(())
}

// ------------------------------------------------------- ending, logging

fn drop_leg(call: Id, leg: &LegId) -> Option<Leg> {
    let gone = c(|calls| {
        let current = calls
            .current
            .as_mut()
            .filter(|current| current.id == call)?;
        let at = current.legs.iter().position(|held| held.id == *leg)?;
        Some(current.legs.remove(at))
    });
    if gone.is_some() {
        emit().call_close(hex(&call), hex(leg));
    }
    gone
}

/// THE CALL IS OVER ON THIS DEVICE: its connections close, the page is
/// told why, and what became of it is written (`outcome`; none: another
/// device of the account writes it, or nothing is to be said). Under the lock.
async fn over(keyring: &Keyring, why: &'static str, outcome: Option<u8>) -> Result<()> {
    let Some(call) = c(|calls| {
        let call = calls.current.take()?;
        calls.done.push_back(call.id);
        if calls.done.len() > 64 {
            calls.done.pop_front();
        }
        calls.last = Some(info(&call, call_state::ENDED, why));
        Some(call)
    }) else {
        return Ok(());
    };
    for leg in &call.legs {
        emit().call_close(hex(&call.id), hex(&leg.id));
    }
    if let Some(info) = c(|calls| calls.last.clone()) {
        emit().call(info);
    }
    let now = pcp::now_ms();
    // A call that was talked in says for how long, whatever ended it.
    let (outcome, secs) = if call.active_ms > 0 {
        (
            Some(call_outcome::ANSWERED),
            (now.saturating_sub(call.active_ms) / 1000) as u32,
        )
    } else {
        (outcome, 0)
    };
    if let Some(outcome) = outcome {
        engine::call_log(
            keyring,
            &call.conv,
            &call.id,
            CallLog {
                from: call.from,
                video: call.video,
                outcome,
                at_ms: call.at_ms,
                secs,
                peer: call.peer,
            },
        )
        .await?;
    }
    Ok(())
}

/// One connection of the call is gone (it was hung up there, lost, or
/// refused here). `tell`: the other end is told why. With the last one the
/// call is over here, unless others still ring.
async fn leg_gone(
    keyring: &Keyring,
    id: Id,
    leg: LegId,
    tell_why: Option<u8>,
    why: &'static str,
) -> Result<()> {
    let Some(gone) = drop_leg(id, &leg) else {
        return Ok(());
    };
    let Some((of, group, outgoing, active, left)) = c(|calls| {
        calls.current.as_ref().map(|call| {
            (
                call.conv,
                call.group,
                call.outgoing,
                call.active_ms > 0,
                call.legs.len(),
            )
        })
    }) else {
        return Ok(());
    };
    if let (Some(tell_why), Some(device)) = (tell_why, gone.device) {
        tell_them(
            keyring,
            gone.account,
            Some(device),
            &gone.instance,
            id,
            of,
            hangup_of(tell_why),
        )
        .await;
    }
    if left > 0 {
        tell();
        return Ok(());
    }
    // THE LAST ONE LEFT of a group call tells the members who are not in it that it is over.
    if group && active {
        let me = keyring.me.account;
        let others: Vec<Account> = with(|core| {
            core.groups.get(&of).map(|group| {
                group
                    .members()
                    .iter()
                    .copied()
                    .filter(|account| *account != me && *account != gone.account)
                    .collect()
            })
        })
        .unwrap_or_default();
        for account in others {
            tell_them(
                keyring,
                account,
                None,
                "",
                id,
                of,
                hangup_of(call_end::OVER),
            )
            .await;
        }
    }
    let outcome = if outgoing {
        call_outcome::NO_ANSWER
    } else {
        call_outcome::MISSED
    };
    over(keyring, if active { "" } else { why }, Some(outcome)).await
}

/// A PAGE JUST STARTED: the connections of the page before went with it,
/// so the call that was on is over here, and the others are told. Under the lock.
///
/// A CALL THAT ONLY RINGS HERE GOES ON RINGING: it has no connection yet,
/// so nothing of it went with a page. (A page the dock loaded behind for a
/// call is handed the offer as it starts; the offer may be taken before
/// the page says that it started, and leaving the call then DECLINED it,
/// by nobody's press.)
pub async fn page_started(keyring: &Keyring) -> Result<()> {
    let Some(id) = c(|calls| went_with_the_page(calls)) else {
        return Ok(());
    };
    leave(keyring, id).await
}

/// The call whose connections went with the page before: the one that is
/// on, unless it only rings here.
fn went_with_the_page(calls: &Calls) -> Option<Id> {
    calls
        .current
        .as_ref()
        .filter(|call| call.state != State::RingingIn)
        .map(|call| call.id)
}

// ------------------------------------------------- what the page asks for

/// `call_start`: calls `others` (the members of `conv`, the user aside), or
/// joins the group call that is on there.
pub async fn start(
    keyring: &Keyring,
    of: Id,
    group: bool,
    others: Vec<Account>,
    video: bool,
) -> Result<Id> {
    let _guard = lock().await;
    if c(|calls| calls.current.is_some()) {
        return Err(Error::new("you are in a call already"));
    }
    if others.is_empty() {
        return Err(Error::new("there is nobody else here to call"));
    }
    if others.len() + 1 > MAX_CALL_PARTIES {
        return Err(Error::new(format!(
            "group calls are limited to {MAX_CALL_PARTIES} people"
        )));
    }
    if !direct::introducer_up()
        && !others
            .iter()
            .any(|account| !direct::channels_to(*account, None).is_empty())
    {
        return Err(Error::new(
            "a call needs Chat open in the dock: nobody can be reached from here",
        ));
    }
    if let Some(account) = engine::pin_missing(keyring, &others).await?.first() {
        return Err(Error::new(format!(
            "{} has not opened Chat yet and cannot be called",
            name(*account)
        )));
    }
    let now = pcp::now_ms();
    let me = keyring.me.account;
    let leg = |account: Account, device: Option<Id>, instance: &str| -> Result<Leg> {
        Ok(Leg {
            id: rand::bytes::<8>()?,
            account,
            device,
            instance: instance.to_string(),
            stage: Stage::Offering,
            my_fp: None,
            their_fp: None,
            offer: String::new(),
            rang: false,
            audio: true,
            video: false,
        })
    };
    // A GROUP CALL THAT IS ON, which this device was asked into and is not in: it is joined.
    let known = c(|calls| {
        calls
            .joinable
            .retain(|known| now.saturating_sub(known.at_ms) < JOINABLE_MS);
        let at = calls.joinable.iter().position(|known| known.conv == of)?;
        Some(calls.joinable.remove(at))
    });
    let call = match known.filter(|known| group && others.contains(&known.party.account)) {
        Some(known) => Call {
            id: known.call,
            conv: of,
            group,
            from: known.from,
            peer: 0,
            outgoing: false,
            video: known.video,
            state: State::Connecting,
            at_ms: now,
            active_ms: 0,
            legs: vec![leg(
                known.party.account,
                Some(known.party.device),
                &known.instance,
            )?],
            audio: true,
            camera: video,
        },
        None => {
            let legs = others
                .iter()
                .map(|account| leg(*account, None, ""))
                .collect::<Result<Vec<_>>>()?;
            Call {
                id: rand::bytes::<16>()?,
                conv: of,
                group,
                from: me,
                peer: if group { 0 } else { others[0] },
                outgoing: true,
                video,
                state: State::RingingOut,
                at_ms: now,
                active_ms: 0,
                legs,
                audio: true,
                camera: video,
            }
        }
    };
    let id = call.id;
    let legs: Vec<(LegId, Account, bool)> = call
        .legs
        .iter()
        .map(|leg| (leg.id, leg.account, leg.device.is_some()))
        .collect();
    c(|calls| {
        calls.last = None;
        calls.current = Some(call);
    });
    tell();
    for (leg, account, join) in legs {
        emit().call_offer(hex(&id), hex(&leg), name(account));
        if join {
            after(CONNECT_MS, id, Timer::Connect(leg));
        }
    }
    after(RING_MS, id, Timer::RingOut);
    Ok(id)
}

/// `call_local`: the description the page made for a connection of the call.
pub async fn local(keyring: &Keyring, id: Id, leg: LegId, sdp: String) -> Result<()> {
    let _guard = lock().await;
    let Some((of, account, device, instance, stage, their_fp, camera)) = c(|calls| {
        let call = calls.current.as_ref().filter(|call| call.id == id)?;
        let held = call.legs.iter().find(|held| held.id == leg)?;
        Some((
            call.conv,
            held.account,
            held.device,
            held.instance.clone(),
            held.stage,
            held.their_fp,
            call.camera,
        ))
    }) else {
        return Ok(());
    };
    let (what, fp, next) = match (stage, their_fp) {
        // (An offer to ONE device is to one that is in the call: it joins this device to it.)
        (Stage::Offering, _) => match call::make_offer(camera, device.is_some(), sdp) {
            Ok(offer) => {
                let fp = offer.fp;
                (CallWhat::Offer(offer), fp, Stage::Offered)
            }
            Err(error) => return refuse(keyring, id, leg, format!("{error:?}")).await,
        },
        (Stage::Answering, Some(their_fp)) => match call::make_answer(camera, their_fp, sdp) {
            Ok(answer) => (CallWhat::Answer(answer.clone()), answer.fp, Stage::Answered),
            Err(error) => return refuse(keyring, id, leg, format!("{error:?}")).await,
        },
        _ => return Ok(()),
    };
    if let Err(error) = say(keyring, account, device, &instance, id, of, what).await {
        return refuse(keyring, id, leg, error.to_string()).await;
    }
    c(|calls| {
        if let Some(held) = calls
            .current
            .as_mut()
            .and_then(|call| call.legs.iter_mut().find(|held| held.id == leg))
        {
            held.my_fp = Some(fp);
            held.stage = next;
        }
    });
    tell();
    Ok(())
}

/// A connection of the call cannot be made from here.
async fn refuse(keyring: &Keyring, id: Id, leg: LegId, why: String) -> Result<()> {
    pcp::log(&format!("chat: a call's connection was given up: {why}"));
    leg_gone(keyring, id, leg, Some(call_end::FAILED), reason::FAILED).await
}

/// `call_accept`: the person accepted the call that rings here.
pub async fn accept(keyring: &Keyring, id: Id, video: bool) -> Result<()> {
    let _guard = lock().await;
    let taken = c(|calls| {
        let call = calls
            .current
            .as_mut()
            .filter(|call| call.id == id && call.state == State::RingingIn)?;
        call.state = State::Connecting;
        call.camera = video;
        let leg = call
            .legs
            .iter_mut()
            .find(|leg| leg.stage == Stage::Ringing)?;
        leg.stage = Stage::Answering;
        Some((leg.id, leg.account, std::mem::take(&mut leg.offer)))
    });
    let Some((leg, account, offer)) = taken else {
        return Err(Error::new("that call does not ring here any more"));
    };
    c(|calls| calls.joinable.retain(|known| known.call != id));
    tell();
    emit().call_answer(hex(&id), hex(&leg), name(account), offer);
    after(CONNECT_MS, id, Timer::Connect(leg));
    // THIS ACCOUNT'S OTHER DEVICES stop ringing: it was taken here.
    let (me, device) = (keyring.me.account, with(|core| core.device));
    tell_them(
        keyring,
        me,
        None,
        "",
        id,
        conv::dm(me, me),
        CallWhat::Taken(CallTaken {
            device,
            accepted: true,
        }),
    )
    .await;
    Ok(())
}

/// `call_hangup` and `call_decline`: the person leaves the call, stops
/// calling, or declines the call that rings here.
pub async fn hangup(keyring: &Keyring, id: Id) -> Result<()> {
    let _guard = lock().await;
    leave(keyring, id).await
}

async fn leave(keyring: &Keyring, id: Id) -> Result<()> {
    let Some((of, state, group, outgoing, active, legs)) = c(|calls| {
        let call = calls.current.as_ref().filter(|call| call.id == id)?;
        let legs: Vec<(Account, Option<Id>, String, Stage)> = call
            .legs
            .iter()
            .map(|leg| (leg.account, leg.device, leg.instance.clone(), leg.stage))
            .collect();
        Some((
            call.conv,
            call.state,
            call.group,
            call.outgoing,
            call.active_ms > 0,
            legs,
        ))
    }) else {
        return Ok(());
    };
    let (me, device) = (keyring.me.account, with(|core| core.device));
    if state == State::RingingIn {
        // A DECLINE: the caller is told, and this account's other devices stop ringing.
        for (account, their, instance, _) in &legs {
            tell_them(
                keyring,
                *account,
                *their,
                instance,
                id,
                of,
                CallWhat::Decline,
            )
            .await;
        }
        tell_them(
            keyring,
            me,
            None,
            "",
            id,
            conv::dm(me, me),
            CallWhat::Taken(CallTaken {
                device,
                accepted: false,
            }),
        )
        .await;
        return over(keyring, reason::DECLINED, Some(call_outcome::DECLINED)).await;
    }
    let mut remain = None;
    for (account, their, instance, stage) in &legs {
        match stage {
            // Whoever still rings stops: the whole account (its devices ring).
            Stage::Offering | Stage::Offered => {
                tell_them(
                    keyring,
                    *account,
                    None,
                    "",
                    id,
                    of,
                    hangup_of(if state == State::RingingOut {
                        call_end::CANCELLED
                    } else {
                        call_end::LEFT
                    }),
                )
                .await
            }
            _ => {
                tell_them(
                    keyring,
                    *account,
                    *their,
                    instance,
                    id,
                    of,
                    hangup_of(call_end::LEFT),
                )
                .await;
                if let (Stage::Verified, Some(their)) = (stage, their) {
                    remain = Some((
                        CallParty {
                            account: *account,
                            device: *their,
                        },
                        instance.clone(),
                    ));
                }
            }
        }
    }
    // (A group call that goes on without this device can be joined again.)
    let verified = legs.iter().filter(|leg| leg.3 == Stage::Verified).count();
    if let (true, true, Some((party, instance))) = (group, verified > 1, remain) {
        let (from, video) = c(|calls| calls.current.as_ref().map(|call| (call.from, call.video)))
            .unwrap_or_default();
        c(|calls| {
            calls.joinable.push(Known {
                call: id,
                conv: of,
                from,
                video,
                party,
                instance,
                at_ms: pcp::now_ms(),
            })
        });
    }
    let outcome = if outgoing {
        call_outcome::CANCELLED
    } else {
        call_outcome::DECLINED
    };
    over(
        keyring,
        if active || !outgoing {
            ""
        } else {
            reason::CANCELLED
        },
        Some(outcome),
    )
    .await
}

/// `call_connected`: a connection stands. ITS FINGERPRINTS AGAINST WHAT
/// WAS SIGNED: equal, and it is verified (the page then sends and plays);
/// not, and it is closed, the other end told, and nothing was sent or played.
pub async fn connected(
    keyring: &Keyring,
    id: Id,
    leg: LegId,
    fp_local: Vec<u8>,
    fp_remote: Vec<u8>,
) -> Result<()> {
    let _guard = lock().await;
    let Some((signed_mine, signed_theirs, stage)) = c(|calls| {
        calls
            .current
            .as_ref()
            .filter(|call| call.id == id)
            .and_then(|call| call.legs.iter().find(|held| held.id == leg))
            .map(|held| (held.my_fp, held.their_fp, held.stage))
    }) else {
        return Ok(());
    };
    if stage == Stage::Verified {
        return Ok(());
    }
    let checked = match (
        stage,
        signed_mine,
        signed_theirs,
        <[u8; 32]>::try_from(fp_local),
        <[u8; 32]>::try_from(fp_remote),
    ) {
        (Stage::Answered, Some(mine), Some(theirs), Ok(local), Ok(remote)) => {
            call::check_connection(&mine, &theirs, &local, &remote).is_ok()
        }
        _ => false,
    };
    if !checked {
        pcp::log("chat: a call's connection is not the one that was signed: it is closed, and nothing was sent or played");
        return leg_gone(
            keyring,
            id,
            leg,
            Some(call_end::UNVERIFIED),
            reason::UNVERIFIED,
        )
        .await;
    }
    let now = pcp::now_ms();
    let Some((of, group, account, device, instance, audio, camera, roster)) = c(|calls| {
        let call = calls.current.as_mut()?;
        call.state = State::Active;
        if call.active_ms == 0 {
            call.active_ms = now;
        }
        let roster: Vec<CallParty> = call
            .legs
            .iter()
            .filter(|held| held.id != leg && held.stage == Stage::Verified)
            .filter_map(|held| {
                Some(CallParty {
                    account: held.account,
                    device: held.device?,
                })
            })
            .collect();
        let held = call.legs.iter_mut().find(|held| held.id == leg)?;
        held.stage = Stage::Verified;
        Some((
            call.conv,
            call.group,
            held.account,
            held.device,
            held.instance.clone(),
            call.audio,
            call.camera,
            roster,
        ))
    }) else {
        return Ok(());
    };
    tell();
    tell_them(
        keyring,
        account,
        device,
        &instance,
        id,
        of,
        CallWhat::Media(CallMedia {
            audio,
            video: camera,
        }),
    )
    .await;
    if group {
        // WHO ELSE IS IN THE CALL: the other end offers to each it has no connection with.
        tell_them(
            keyring,
            account,
            device,
            &instance,
            id,
            of,
            CallWhat::Roster(CallRoster { parties: roster }),
        )
        .await;
    }
    Ok(())
}

/// `call_lost`: the page could not make a connection, or it ended.
pub async fn lost(keyring: &Keyring, id: Id, leg: LegId) -> Result<()> {
    let _guard = lock().await;
    leg_gone(keyring, id, leg, Some(call_end::FAILED), reason::FAILED).await
}

/// `call_media`: what this device sends now.
pub async fn media(keyring: &Keyring, id: Id, audio: bool, video: bool) -> Result<()> {
    let _guard = lock().await;
    let Some((of, legs)) = c(|calls| {
        let call = calls.current.as_mut().filter(|call| call.id == id)?;
        if (call.audio, call.camera) == (audio, video) {
            return None;
        }
        (call.audio, call.camera) = (audio, video);
        Some((
            call.conv,
            call.legs
                .iter()
                .filter(|leg| leg.stage == Stage::Verified)
                .map(|leg| (leg.account, leg.device, leg.instance.clone()))
                .collect::<Vec<_>>(),
        ))
    }) else {
        return Ok(());
    };
    tell();
    for (account, device, instance) in legs {
        tell_them(
            keyring,
            account,
            device,
            &instance,
            id,
            of,
            CallWhat::Media(CallMedia { audio, video }),
        )
        .await;
    }
    Ok(())
}

// ------------------------------------------------------ what arrives

/// A SIGNAL OF A CALL ARRIVED, said by its carrier to be from `from` (the
/// node's word through the dock; a verified channel's account). Nothing in
/// it is acted on before: it is from an account the user knows (or the
/// user's own); its signature verifies under that account's PINNED key, as
/// the kind of envelope it came in; it opens with this account's key; it is
/// of a conversation the two share; it is fresh, not seen before, not this
/// device's own, and for this device.
pub async fn signal_in(from: Account, via: Via, sealed: Sealed, kind: Kind) -> Result<()> {
    let Ok(keyring) = keyring() else {
        return Ok(());
    };
    // (A channel's frames are handled under the lock already.)
    let _guard = match via {
        Via::Peer(_) => Some(lock().await),
        Via::Channel => None,
    };
    let (me, device) = with(|core| (core.me, core.device));
    if sealed.from != from || sealed.suite != wire::SUITE_ROOTS {
        return Ok(());
    }
    if from != me && !with(|core| core.known(from)) {
        // A stranger rings nowhere, and learns nothing.
        return Ok(());
    }
    if !engine::pin_missing(&keyring, &[from]).await?.is_empty() {
        return Ok(());
    }
    let slot = match engine::check_again(&keyring, &sealed, kind).await? {
        Ok(slot) => slot,
        Err(reject) => {
            pcp::log(&format!(
                "chat: a call's signal said to be of {} was dropped: {reject:?}",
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
                "chat: a call's signal said to be of {} was dropped: {other:?}",
                name(from)
            ));
            return Ok(());
        }
    };
    let Body::Call(signal) = message.body else {
        return Ok(());
    };
    let now = pcp::now_ms();
    if call::kind_of(&signal.what).what() != kind.what()
        || !call::fresh(now, message.sent_ms)
        || signal.from_device == device
        || signal.to_device.is_some_and(|to| to != device)
    {
        return Ok(());
    }
    if c(|calls| {
        if calls.seen.contains(&message.id) {
            return true;
        }
        calls.seen.push_back(message.id);
        if calls.seen.len() > 256 {
            calls.seen.pop_front();
        }
        false
    }) {
        return Ok(());
    }
    let instance = match &via {
        Via::Peer(instance) => instance.clone(),
        Via::Channel => String::new(),
    };
    let (id, their) = (signal.call, signal.from_device);
    let of = message.conv;
    if from == me {
        // FROM THIS ACCOUNT'S OWN OTHER DEVICE: only that the call was taken there.
        if let CallWhat::Taken(taken) = signal.what {
            if taken.device == their
                && c(|calls| {
                    calls
                        .current
                        .as_ref()
                        .is_some_and(|call| call.id == id && call.state == State::RingingIn)
                })
            {
                // (That device writes what became of it; it reaches this one as state.)
                over(
                    &keyring,
                    if taken.accepted {
                        reason::ELSEWHERE
                    } else {
                        reason::DECLINED_ELSEWHERE
                    },
                    None,
                )
                .await?;
            }
        }
        return Ok(());
    }
    // (Of a conversation that is no request, which this account is still in.)
    let (group, members) = with(|core| match core.groups.get(&of) {
        Some(group) => (true, group.members().len()),
        None => (false, 2),
    });
    if with(|core| {
        core.convs
            .get(&of)
            .is_none_or(|row| row.request || row.left)
    }) {
        return Ok(());
    }
    match signal.what {
        CallWhat::Offer(offer) => {
            if let Err(error) = call::check_offer(&offer) {
                pcp::log(&format!(
                    "chat: a call's offer of {} was dropped: {error:?}",
                    name(from)
                ));
                return Ok(());
            }
            if members > MAX_CALL_PARTIES || c(|calls| calls.done.contains(&id)) {
                return Ok(());
            }
            let new_leg = |stage: Stage| -> Result<Leg> {
                Ok(Leg {
                    id: rand::bytes::<8>()?,
                    account: from,
                    device: Some(their),
                    instance: instance.clone(),
                    stage,
                    my_fp: None,
                    their_fp: Some(offer.fp),
                    offer: offer.sdp.clone(),
                    rang: false,
                    audio: true,
                    video: offer.video,
                })
            };
            enum Do {
                Nothing,
                /// Another member of the call this device is in offers a connection: answered at once.
                Mesh,
                /// The same, and this device's own offer to it is withdrawn (glare).
                MeshOverMine(LegId),
                /// Both called each other: this device's call is withdrawn and the other's answered at once.
                GlareYield,
                Busy,
                Over,
                Ring,
            }
            let what = c(|calls| match calls.current.as_ref() {
                Some(call) if call.id == id => {
                    if !offer.join || !call.group || call.state == State::RingingIn {
                        return Do::Nothing;
                    }
                    match call.legs.iter().find(|leg| leg.account == from) {
                        Some(leg) if matches!(leg.stage, Stage::Offering | Stage::Offered) => {
                            if call::my_offer_stands(me, from) {
                                Do::Nothing
                            } else {
                                Do::MeshOverMine(leg.id)
                            }
                        }
                        Some(_) => Do::Nothing,
                        None if call.legs.len() + 2 > MAX_CALL_PARTIES => Do::Nothing,
                        None => Do::Mesh,
                    }
                }
                Some(call)
                    if !offer.join
                        && !call.group
                        && call.conv == of
                        && call.state == State::RingingOut =>
                {
                    if call::my_offer_stands(me, from) {
                        Do::Nothing
                    } else {
                        Do::GlareYield
                    }
                }
                Some(_) if offer.join => Do::Over,
                Some(_) => Do::Busy,
                None if offer.join => Do::Over,
                None => Do::Ring,
            });
            match what {
                Do::Nothing => {}
                Do::Over => {
                    tell_them(
                        &keyring,
                        from,
                        Some(their),
                        &instance,
                        id,
                        of,
                        hangup_of(call_end::OVER),
                    )
                    .await
                }
                Do::Busy => {
                    tell_them(
                        &keyring,
                        from,
                        Some(their),
                        &instance,
                        id,
                        of,
                        CallWhat::Busy,
                    )
                    .await;
                    engine::call_log(
                        &keyring,
                        &of,
                        &id,
                        CallLog {
                            from,
                            video: offer.video,
                            outcome: call_outcome::MISSED,
                            at_ms: now,
                            secs: 0,
                            peer: if group { 0 } else { from },
                        },
                    )
                    .await?;
                }
                Do::Mesh | Do::MeshOverMine(_) => {
                    if let Do::MeshOverMine(mine) = what {
                        drop_leg(id, &mine);
                    }
                    let leg = new_leg(Stage::Answering)?;
                    let leg_id = leg.id;
                    c(|calls| calls.current.as_mut().map(|call| call.legs.push(leg)));
                    tell();
                    emit().call_answer(hex(&id), hex(&leg_id), name(from), offer.sdp);
                    after(CONNECT_MS, id, Timer::Connect(leg_id));
                }
                Do::GlareYield => {
                    // THE LOWER ACCOUNT'S OFFER STANDS: this device's own call is withdrawn (it rings nowhere any
                    // more and leaves no line), and the other's is answered at once: both pressed "call".
                    let mine = c(|calls| calls.current.as_ref().map(|call| call.id));
                    if let Some(mine) = mine {
                        tell_them(
                            &keyring,
                            from,
                            None,
                            "",
                            mine,
                            of,
                            hangup_of(call_end::GLARE),
                        )
                        .await;
                    }
                    let camera = c(|calls| calls.current.as_ref().is_some_and(|call| call.camera));
                    over(&keyring, "", None).await?;
                    let leg = new_leg(Stage::Answering)?;
                    let leg_id = leg.id;
                    c(|calls| {
                        calls.last = None;
                        calls.current = Some(Call {
                            id,
                            conv: of,
                            group,
                            from,
                            peer: if group { 0 } else { from },
                            outgoing: false,
                            video: offer.video,
                            state: State::Connecting,
                            at_ms: now,
                            active_ms: 0,
                            legs: vec![leg],
                            audio: true,
                            camera,
                        });
                    });
                    tell();
                    emit().call_answer(hex(&id), hex(&leg_id), name(from), offer.sdp);
                    after(CONNECT_MS, id, Timer::Connect(leg_id));
                    tell_them(
                        &keyring,
                        me,
                        None,
                        "",
                        id,
                        conv::dm(me, me),
                        CallWhat::Taken(CallTaken {
                            device,
                            accepted: true,
                        }),
                    )
                    .await;
                }
                Do::Ring => {
                    let leg = new_leg(Stage::Ringing)?;
                    c(|calls| {
                        calls.last = None;
                        calls.current = Some(Call {
                            id,
                            conv: of,
                            group,
                            from,
                            peer: if group { 0 } else { from },
                            outgoing: false,
                            video: offer.video,
                            state: State::RingingIn,
                            at_ms: now,
                            active_ms: 0,
                            legs: vec![leg],
                            audio: true,
                            camera: false,
                        });
                        if group {
                            calls.joinable.retain(|known| known.conv != of);
                            calls.joinable.push(Known {
                                call: id,
                                conv: of,
                                from,
                                video: offer.video,
                                party: CallParty {
                                    account: from,
                                    device: their,
                                },
                                instance: instance.clone(),
                                at_ms: now,
                            });
                        }
                    });
                    tell();
                    tell_them(
                        &keyring,
                        from,
                        Some(their),
                        &instance,
                        id,
                        of,
                        CallWhat::Ringing,
                    )
                    .await;
                    after(RING_MS + RING_GRACE_MS, id, Timer::RingIn);
                }
            }
        }
        CallWhat::Answer(answer) => {
            enum Do {
                Nothing,
                Take(LegId, [u8; 32]),
                Elsewhere,
            }
            let what = c(|calls| {
                let Some(call) = calls.current.as_ref().filter(|call| call.id == id) else {
                    return Do::Nothing;
                };
                match call.legs.iter().find(|leg| leg.account == from) {
                    Some(leg)
                        if leg.stage == Stage::Offered
                            && leg.device.is_none_or(|device| device == their) =>
                    {
                        leg.my_fp.map_or(Do::Nothing, |fp| Do::Take(leg.id, fp))
                    }
                    // ANOTHER DEVICE of the account answered first: this one is not needed.
                    Some(leg)
                        if matches!(leg.stage, Stage::Answered | Stage::Verified)
                            && leg.device != Some(their) =>
                    {
                        Do::Elsewhere
                    }
                    _ => Do::Nothing,
                }
            });
            match what {
                Do::Nothing => {}
                Do::Elsewhere => {
                    tell_them(
                        &keyring,
                        from,
                        Some(their),
                        &instance,
                        id,
                        of,
                        hangup_of(call_end::ELSEWHERE),
                    )
                    .await
                }
                Do::Take(leg, my_fp) => {
                    // THE ANSWER NAMES THE OFFER IT ANSWERS (this device's certificate) and its own certificate,
                    // which its description must name too: anything else is not an answer to this call.
                    if let Err(error) = call::check_answer(&answer, &my_fp) {
                        pcp::log(&format!(
                            "chat: a call's answer of {} was refused: {error:?}",
                            name(from)
                        ));
                        c(|calls| {
                            calls
                                .current
                                .as_mut()
                                .and_then(|call| call.legs.iter_mut().find(|held| held.id == leg))
                                .map(|held| held.device = Some(their))
                        });
                        return leg_gone(
                            &keyring,
                            id,
                            leg,
                            Some(call_end::UNVERIFIED),
                            reason::UNVERIFIED,
                        )
                        .await;
                    }
                    c(|calls| {
                        let Some(call) = calls.current.as_mut() else {
                            return;
                        };
                        if call.state == State::RingingOut {
                            call.state = State::Connecting;
                        }
                        if let Some(held) = call.legs.iter_mut().find(|held| held.id == leg) {
                            held.device = Some(their);
                            held.instance = instance.clone();
                            held.their_fp = Some(answer.fp);
                            held.video = answer.video;
                            held.stage = Stage::Answered;
                        }
                    });
                    tell();
                    emit().call_accept(hex(&id), hex(&leg), answer.sdp);
                    after(CONNECT_MS, id, Timer::Connect(leg));
                }
            }
        }
        CallWhat::Ringing => {
            if c(|calls| {
                let leg = calls
                    .current
                    .as_mut()
                    .filter(|call| call.id == id)
                    .and_then(|call| {
                        call.legs
                            .iter_mut()
                            .find(|leg| leg.account == from && leg.stage == Stage::Offered)
                    });
                leg.is_some_and(|leg| !std::mem::replace(&mut leg.rang, true))
            }) {
                tell();
            }
        }
        CallWhat::Decline | CallWhat::Busy => {
            let busy = signal.what == CallWhat::Busy;
            let Some(leg) = c(|calls| {
                calls
                    .current
                    .as_ref()
                    .filter(|call| call.id == id && call.outgoing)
                    .and_then(|call| {
                        call.legs
                            .iter()
                            .find(|leg| {
                                leg.account == from
                                    && matches!(leg.stage, Stage::Offering | Stage::Offered)
                            })
                            .map(|leg| leg.id)
                    })
            }) else {
                return Ok(());
            };
            drop_leg(id, &leg);
            if busy {
                // (Its other devices, which ring, stop: the account is in a call.)
                tell_them(&keyring, from, None, "", id, of, hangup_of(call_end::BUSY)).await;
            }
            if c(|calls| {
                calls
                    .current
                    .as_ref()
                    .is_some_and(|call| call.legs.is_empty())
            }) {
                let (why, outcome) = if busy {
                    (reason::BUSY, call_outcome::BUSY)
                } else {
                    (reason::DECLINED, call_outcome::DECLINED)
                };
                over(&keyring, why, Some(outcome)).await?;
            } else {
                tell();
            }
        }
        CallWhat::Hangup(end) => {
            if end.reason == call_end::OVER || end.reason == call_end::CANCELLED {
                c(|calls| calls.joinable.retain(|known| known.call != id));
            }
            let Some((state, leg)) = c(|calls| {
                let call = calls.current.as_ref().filter(|call| call.id == id)?;
                Some((
                    call.state,
                    call.legs
                        .iter()
                        .find(|leg| {
                            leg.account == from && leg.device.is_none_or(|device| device == their)
                        })
                        .map(|leg| leg.id),
                ))
            }) else {
                return Ok(());
            };
            if state == State::RingingIn {
                // THE CALLER GAVE UP (or the account that called is busy elsewhere, or the call is over): it stops ringing.
                return match (leg, end.reason) {
                    (None, _) => Ok(()),
                    (_, call_end::GLARE) => over(&keyring, "", None).await,
                    (_, call_end::ELSEWHERE) => over(&keyring, reason::ELSEWHERE, None).await,
                    _ => over(&keyring, reason::MISSED, Some(call_outcome::MISSED)).await,
                };
            }
            if let Some(leg) = leg {
                let why = match end.reason {
                    call_end::UNVERIFIED => reason::UNVERIFIED,
                    call_end::OVER => reason::OVER,
                    call_end::ELSEWHERE => reason::ELSEWHERE,
                    call_end::FAILED => reason::FAILED,
                    _ => "",
                };
                leg_gone(&keyring, id, leg, None, why).await?;
            }
        }
        CallWhat::Media(said) => {
            if c(|calls| {
                let leg = calls
                    .current
                    .as_mut()
                    .filter(|call| call.id == id)
                    .and_then(|call| {
                        call.legs.iter_mut().find(|leg| {
                            leg.account == from
                                && leg.device == Some(their)
                                && leg.stage == Stage::Verified
                        })
                    });
                leg.is_some_and(|leg| {
                    let moved = (leg.audio, leg.video) != (said.audio, said.video);
                    (leg.audio, leg.video) = (said.audio, said.video);
                    moved
                })
            }) {
                tell();
            }
        }
        CallWhat::Roster(roster) => {
            // FROM A VERIFIED END of a group call this device is in: a connection is offered to each member it
            // names that this device has none with (to that one device: it is in the call, and answers at once).
            let wanted: Vec<CallParty> = c(|calls| {
                let Some(call) = calls
                    .current
                    .as_ref()
                    .filter(|call| call.id == id && call.group)
                else {
                    return Vec::new();
                };
                if !call.legs.iter().any(|leg| {
                    leg.account == from && leg.device == Some(their) && leg.stage == Stage::Verified
                }) {
                    return Vec::new();
                }
                let room = MAX_CALL_PARTIES.saturating_sub(call.legs.len() + 1);
                roster
                    .parties
                    .iter()
                    .filter(|party| {
                        party.account != me
                            && !call.legs.iter().any(|leg| leg.account == party.account)
                    })
                    .take(room)
                    .cloned()
                    .collect()
            });
            let members: Vec<CallParty> = with(|core| {
                core.groups.get(&of).map(|group| {
                    wanted
                        .into_iter()
                        .filter(|party| group.is_member(party.account))
                        .collect()
                })
            })
            .unwrap_or_default();
            for party in members {
                if !engine::pin_missing(&keyring, &[party.account])
                    .await?
                    .is_empty()
                {
                    continue;
                }
                let leg = Leg {
                    id: rand::bytes::<8>()?,
                    account: party.account,
                    device: Some(party.device),
                    instance: String::new(),
                    stage: Stage::Offering,
                    my_fp: None,
                    their_fp: None,
                    offer: String::new(),
                    rang: false,
                    audio: true,
                    video: false,
                };
                let leg_id = leg.id;
                c(|calls| calls.current.as_mut().map(|call| call.legs.push(leg)));
                emit().call_offer(hex(&id), hex(&leg_id), name(party.account));
                after(CONNECT_MS, id, Timer::Connect(leg_id));
            }
            tell();
        }
        // (Only ever from this account's own device: handled above.)
        CallWhat::Taken(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls_with(state: State, outgoing: bool) -> Calls {
        Calls {
            current: Some(Call {
                id: [7; 16],
                conv: [1; 16],
                group: false,
                from: 2,
                peer: 2,
                outgoing,
                video: false,
                state,
                at_ms: 0,
                active_ms: 0,
                legs: Vec::new(),
                audio: true,
                camera: false,
            }),
            ..Calls::default()
        }
    }

    /// A page the dock loaded behind for a call is handed the offer as it
    /// starts: the offer can be taken before the page says that it started.
    /// Leaving the call then declined it, by nobody's press.
    #[test]
    fn a_page_that_starts_does_not_end_a_call_that_only_rings_here() {
        assert_eq!(
            went_with_the_page(&calls_with(State::RingingIn, false)),
            None
        );
    }

    /// Every other call had (or was making) connections in the page before: it is over here.
    #[test]
    fn a_page_that_starts_ends_the_call_that_was_on() {
        for (state, outgoing) in [
            (State::RingingOut, true),
            (State::Connecting, false),
            (State::Connecting, true),
            (State::Active, false),
            (State::Active, true),
        ] {
            assert_eq!(
                went_with_the_page(&calls_with(state, outgoing)),
                Some([7; 16]),
                "{state:?}"
            );
        }
        assert_eq!(went_with_the_page(&Calls::default()), None);
    }
}
