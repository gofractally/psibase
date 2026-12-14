//! WHAT THE TRACKER (`x-swarm`) UNDERSTANDS AND SAYS, with no node in it.
//!
//! The socket speaks the protocol of a library we do not own
//! (p2p-media-loader's tracker client: WebTorrent's announce, JSON in text
//! frames). That is the one exception to "our data is pssz", at the one
//! door that talks to that library. This file is the whole of it:
//!
//! - THREE KINDS OF MESSAGE are understood: an announce (with offers), an
//!   answer to an offer, and "stopped". Anything else is nothing.
//! - WHAT IS PASSED ON IS MADE HERE, from the few members named below.
//!   Nothing a client sent is copied through as it came, so a client
//!   cannot put a member of its own into what another client receives.
//! - IT NEVER CARRIES MEDIA: the only long text is an SDP, bounded.

use serde_json::{json, Value};

/// The most bytes one message from a client may have.
pub const MAX_MESSAGE: usize = 16 * 1024;
/// The most offers one announce may carry.
pub const MAX_OFFERS: usize = 10;
/// The most characters of an id (an info hash, a peer id, an offer id).
pub const MAX_ID: usize = 64;
/// The most bytes of one session description.
pub const MAX_SDP: usize = 8 * 1024;
/// How often a client is told to announce (seconds).
pub const INTERVAL_S: u32 = 60;
/// The most sockets one account may hold at this node.
pub const MAX_SOCKETS: usize = 4;
/// The most peers of one room that are looked at to hand offers to.
pub const MAX_LOOKED: usize = 64;
/// How long a socket may live; after it the viewer needs a new pass.
pub const SOCKET_LIFE_MS: u64 = 3_600_000;
/// A socket's allowance: `BURST` messages, and `PER_SECOND` more each second.
pub const BURST: u32 = 20;
pub const PER_SECOND: u32 = 2;

/// A socket that said nothing for this long is SILENT (two announce intervals): it is closed and leaves its rooms.
pub const SILENT_MS: u64 = 2 * INTERVAL_S as u64 * 1000;
/// How many silent sockets one request closes (there is no timer: they go when somebody else speaks or arrives).
pub const SWEEP: usize = 8;
/// The most peers one room keeps, where the node's operator set no other bound (`max_peers`).
pub const MAX_PEERS: u32 = 2000;
/// The largest bound an operator may set.
pub const MAX_PEERS_SETTING: u32 = 100_000;

/// A room's bound, from the operator's setting. 0: none was set, the default.
pub fn room_bound(setting: u32) -> u32 {
    if setting == 0 {
        MAX_PEERS
    } else {
        setting
    }
}

/// Whether `setting` is one an operator may write: 0 (back to the default) or a bound up to the largest.
pub fn bound_ok(setting: u64) -> bool {
    setting <= MAX_PEERS_SETTING as u64
}

/// Whether a socket last heard at `heard_ms` is silent at `now_ms`. A clock that went back makes nobody silent.
pub fn silent(heard_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(heard_ms) > SILENT_MS
}

/// The newest time a socket can have been heard at and be silent at `now_ms`; None: nobody can be yet.
pub fn silent_before(now_ms: u64) -> Option<u64> {
    now_ms.checked_sub(SILENT_MS)
}

/// HOW MANY PEERS A ROOM HOLDS, KNOWN FOR CERTAIN from a walk of it that asked for `MAX_LOOKED + 1` rows and got
/// `rows`: fewer than it asked for means the walk reached the room's end, and what it saw is the room. None: the
/// room is larger than what was looked at, and its size is not known from this walk.
pub fn whole_room(rows: usize) -> Option<u32> {
    (rows <= MAX_LOOKED).then_some(rows as u32)
}

/// Whether a room of at most `bound` peers that holds `peers` takes one more. (The silent are dropped before this is asked.)
pub fn room_takes(peers: u32, bound: u32) -> bool {
    peers < bound
}

/// One offer of an announce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub offer_id: String,
    pub sdp: String,
}

/// What a client said, as far as the tracker understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// "I am `peer_id` in `info_hash`; hand these offers to others."
    Announce {
        info_hash: String,
        peer_id: String,
        offers: Vec<Offer>,
    },
    /// "This answers `to_peer_id`'s offer `offer_id`."
    Answer {
        info_hash: String,
        peer_id: String,
        to_peer_id: String,
        offer_id: String,
        sdp: String,
    },
    /// "I am leaving `info_hash`."
    Stopped { info_hash: String, peer_id: String },
}

impl Said {
    pub fn info_hash(&self) -> &str {
        match self {
            Said::Announce { info_hash, .. } | Said::Answer { info_hash, .. } | Said::Stopped { info_hash, .. } => info_hash,
        }
    }
    pub fn peer_id(&self) -> &str {
        match self {
            Said::Announce { peer_id, .. } | Said::Answer { peer_id, .. } | Said::Stopped { peer_id, .. } => peer_id,
        }
    }
}

fn id(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty() && text.chars().count() <= MAX_ID).map(str::to_string)
}

fn sdp(value: &Value, kind: &str) -> Option<String> {
    (value["type"] == kind).then_some(())?;
    value["sdp"].as_str().filter(|text| !text.is_empty() && text.len() <= MAX_SDP).map(str::to_string)
}

/// What `text` says; None: nothing this tracker understands (too long,
/// not JSON, another action, a member that is not what it must be). An
/// announce keeps its first [`MAX_OFFERS`] well-made offers.
pub fn read(text: &str) -> Option<Said> {
    if text.len() > MAX_MESSAGE {
        return None;
    }
    let message: Value = serde_json::from_str(text).ok()?;
    if message["action"] != "announce" {
        return None;
    }
    let (info_hash, peer_id) = (id(&message["info_hash"])?, id(&message["peer_id"])?);
    if !message["to_peer_id"].is_null() {
        return Some(Said::Answer {
            info_hash,
            peer_id,
            to_peer_id: id(&message["to_peer_id"])?,
            offer_id: id(&message["offer_id"])?,
            sdp: sdp(&message["answer"], "answer")?,
        });
    }
    if message["event"] == "stopped" {
        return Some(Said::Stopped { info_hash, peer_id });
    }
    let offers = message["offers"]
        .as_array()
        .map(|offers| {
            offers
                .iter()
                .filter_map(|made| Some(Offer { offer_id: id(&made["offer_id"])?, sdp: sdp(&made["offer"], "offer")? }))
                .take(MAX_OFFERS)
                .collect()
        })
        .unwrap_or_default();
    Some(Said::Announce { info_hash, peer_id, offers })
}

/// The tracker's answer to an announce: when to announce again, and how many are in the room.
pub fn announced(info_hash: &str, peers: usize) -> String {
    json!({ "action": "announce", "info_hash": info_hash, "interval": INTERVAL_S, "complete": 0, "incomplete": peers }).to_string()
}

/// An offer of `from`, as another peer of the room is handed it.
pub fn offer_for(info_hash: &str, from: &str, offer: &Offer) -> String {
    json!({ "action": "announce", "info_hash": info_hash, "peer_id": from, "offer_id": offer.offer_id, "offer": { "type": "offer", "sdp": offer.sdp } }).to_string()
}

/// An answer of `from`, as the peer that made the offer is handed it.
pub fn answer_for(info_hash: &str, from: &str, offer_id: &str, sdp: &str) -> String {
    json!({ "action": "announce", "info_hash": info_hash, "peer_id": from, "offer_id": offer_id, "answer": { "type": "answer", "sdp": sdp } }).to_string()
}

/// WHICH OF A ROOM'S OTHER PEERS ARE HANDED AN ANNOUNCE'S OFFERS: one
/// offer a peer, never the announcer itself, the choice turning with
/// `turn` so that the same few are not always first. `others`: the peers
/// looked at (not the announcer). Answers, for offer `i`, the index into
/// `others`.
pub fn handed(offers: usize, others: usize, turn: u64) -> Vec<usize> {
    if others == 0 {
        return Vec::new();
    }
    let from = (turn % others as u64) as usize;
    (0..offers.min(others)).map(|i| (from + i) % others).collect()
}

/// A socket's allowance at `now_ms`, in thousandths of a message: what it
/// had at `at_ms` and what it gained since, never over the burst.
pub fn units_at(units: u32, at_ms: u64, now_ms: u64) -> u32 {
    let gained = now_ms.saturating_sub(at_ms).saturating_mul(PER_SECOND as u64);
    (units as u64).saturating_add(gained).min(BURST as u64 * 1000) as u32
}

/// The `Sec-WebSocket-Accept` of a handshake's `Sec-WebSocket-Key` (RFC 6455, 4.2.2).
pub fn accept_key(key: &str) -> String {
    use base64::Engine;
    use sha1::Digest;
    let mut hash = sha1::Sha1::new();
    hash.update(key.trim().as_bytes());
    hash.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(hash.finalize())
}

/// Whether a request's headers ask for a websocket as the standard says:
/// the key to answer, or None.
pub fn handshake_key<'a>(header: impl Fn(&str) -> Option<&'a str>) -> Option<&'a str> {
    let has = |name: &str, word: &str| header(name).is_some_and(|value| value.split(',').any(|part| part.trim().eq_ignore_ascii_case(word)));
    if !has("upgrade", "websocket") || !has("connection", "upgrade") || header("sec-websocket-version").map(str::trim) != Some("13") {
        return None;
    }
    use base64::Engine;
    header("sec-websocket-key").map(str::trim).filter(|key| base64::engine::general_purpose::STANDARD.decode(key).is_ok_and(|raw| raw.len() == 16))
}

#[cfg(test)]
mod tests;
