//! A CALL: what is pure of it. The media of a call (sound, pictures) rides
//! a WebRTC connection of its own between two devices; who the other end
//! of that connection is, is decided HERE and by nothing else.
//!
//! HOW A CALL IS AUTHENTICATED. A WebRTC connection is encrypted by DTLS
//! between two certificates that each browser makes for that connection
//! alone; the session description (SDP) of each side names the SHA-256
//! fingerprint of its certificate, and a browser completes DTLS only with
//! the certificate the description it was given names. So whoever chooses
//! the descriptions chooses who is talked to: a node, an introducer or a
//! relay that could swap one would sit in the middle. Therefore:
//!
//! 1. THE OFFER (`wire::CallOffer`, in the envelope `call-offer`) carries
//!    the offerer's description and, as a field of its own, `fp`: the
//!    fingerprint that description names ([`make_offer`] reads it out of
//!    the very text that is sent; [`check_offer`] refuses an offer whose
//!    field and text disagree, or whose text names two certificates).
//! 2. THE ANSWER (`wire::CallAnswer`, in `call-answer`) carries the
//!    answerer's description, its fingerprint `fp`, and `offer_fp`: the
//!    fingerprint of the offer it answers. Both ends of the connection are
//!    named in one signed record ([`make_answer`], [`check_answer`]).
//! 3. Both are a `Message` SEALED to the other account's key in Chat and
//!    SIGNED by the sender's (`crate::seal`, kinds `CallOffer` and
//!    `CallAnswer`): the signature is the account's vault's, over SHA-256
//!    of the whole `Sealed` (so over the ciphertext of the description and
//!    the fingerprints, the call's id, the conversation, the time, the
//!    devices), under the context `chat/call-offer/3` or
//!    `chat/call-answer/3`. Nothing in one is looked at before that
//!    signature verifies under the sender's PINNED key.
//! 4. WHEN THE CONNECTION STANDS, each side's page reads the two
//!    fingerprints of the descriptions the connection actually uses, and
//!    [`check_connection`] compares them with what was signed: this side's
//!    own with what this side signed, the other side's with what THE OTHER
//!    ACCOUNT signed. Only then is the connection "verified", and only
//!    then does the page hand its microphone and camera to the connection
//!    and play what arrives. A mismatch ends the call (`call_end::
//!    UNVERIFIED`); nothing was sent or played.
//!
//! A REPLAYED OFFER (an old, validly signed one sent again): it is refused
//! by its age ([`fresh`]: `sent_ms` is inside what is signed), by its
//! message id and its call id (the device remembers both), and it could
//! not be completed anyway: the answer is sealed to the real caller, and
//! the certificate it names died with the connection it was made for.

use crate::seal::Kind;
use crate::wire::{Account, CallAnswer, CallOffer, CallWhat, MAX_SDP};

/// How long a call rings before it is "No answer" (the caller) and "Missed
/// call" (the called).
pub const RING_MS: u64 = 45_000;
/// A device that rings stops by itself this long after `RING_MS`, should
/// the caller's word that it gave up not arrive.
pub const RING_GRACE_MS: u64 = 5_000;
/// A signal that says a time further than this from now is not acted on.
pub const FRESH_MS: u64 = 120_000;
/// From an accepted call to a verified connection: longer, and it failed.
pub const CONNECT_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallError {
    /// The description is empty or longer than `MAX_SDP`.
    BadSdp,
    /// The description names no SHA-256 fingerprint, a malformed one, or
    /// two different ones.
    NoFingerprint,
    /// The signed fingerprint is not the one the signed description names.
    FieldAndSdpDisagree,
    /// The answer is to another offer than this device made.
    NotMyOffer,
    /// Both ends name one certificate: this device's own description sent back.
    Reflected,
    /// The connection is not between the two certificates that were signed.
    WrongFingerprint,
}

/// THE DTLS FINGERPRINT A DESCRIPTION NAMES: the bytes of its
/// `a=fingerprint:sha-256 AB:CD:...` line(s). None where there is none,
/// one is malformed, or two differ (which the connection would use is then
/// not known, and nothing is signed rather than something wrong). A
/// fingerprint of another hash than SHA-256 makes it none as well: the
/// connection could be bound to that one, which nothing here signed.
pub fn sdp_fingerprint(sdp: &str) -> Option<[u8; 32]> {
    let mut found: Option<[u8; 32]> = None;
    for line in sdp.lines() {
        let Some(rest) = line.trim_end().strip_prefix("a=fingerprint:") else {
            continue;
        };
        let mut words = rest.split_ascii_whitespace();
        let (Some(hash), Some(value), None) = (words.next(), words.next(), words.next()) else {
            return None;
        };
        if !hash.eq_ignore_ascii_case("sha-256") {
            return None;
        }
        let mut out = [0u8; 32];
        let mut n = 0;
        for byte in value.split(':') {
            if n == 32 || byte.len() != 2 {
                return None;
            }
            out[n] = u8::from_str_radix(byte, 16).ok()?;
            n += 1;
        }
        if n != 32 || found.is_some_and(|held| held != out) {
            return None;
        }
        found = Some(out);
    }
    found
}

fn fingerprint_of(sdp: &str) -> Result<[u8; 32], CallError> {
    if sdp.is_empty() || sdp.len() > MAX_SDP {
        return Err(CallError::BadSdp);
    }
    sdp_fingerprint(sdp).ok_or(CallError::NoFingerprint)
}

/// The offer of this device: its description, and the fingerprint it names.
pub fn make_offer(video: bool, join: bool, sdp: String) -> Result<CallOffer, CallError> {
    Ok(CallOffer {
        video,
        join,
        fp: fingerprint_of(&sdp)?,
        sdp,
    })
}

/// An offer that arrived (its envelope's signature verified already).
pub fn check_offer(offer: &CallOffer) -> Result<(), CallError> {
    if fingerprint_of(&offer.sdp)? != offer.fp {
        return Err(CallError::FieldAndSdpDisagree);
    }
    Ok(())
}

/// The answer of this device to `offer`: its description, its fingerprint,
/// and the offer's.
pub fn make_answer(video: bool, offer_fp: [u8; 32], sdp: String) -> Result<CallAnswer, CallError> {
    let fp = fingerprint_of(&sdp)?;
    if fp == offer_fp {
        return Err(CallError::Reflected);
    }
    Ok(CallAnswer {
        video,
        fp,
        offer_fp,
        sdp,
    })
}

/// An answer that arrived, against the fingerprint this device signed in
/// its offer.
pub fn check_answer(answer: &CallAnswer, my_fp: &[u8; 32]) -> Result<(), CallError> {
    if &answer.offer_fp != my_fp {
        return Err(CallError::NotMyOffer);
    }
    if fingerprint_of(&answer.sdp)? != answer.fp {
        return Err(CallError::FieldAndSdpDisagree);
    }
    if &answer.fp == my_fp {
        return Err(CallError::Reflected);
    }
    Ok(())
}

/// THE CONNECTION THAT STANDS against what was signed: `signed_mine` is
/// the fingerprint this device signed (in its offer or its answer),
/// `signed_theirs` the one the other account signed; `local` and `remote`
/// are what the page read from the descriptions the connection uses.
pub fn check_connection(
    signed_mine: &[u8; 32],
    signed_theirs: &[u8; 32],
    local: &[u8; 32],
    remote: &[u8; 32],
) -> Result<(), CallError> {
    if local != signed_mine || remote != signed_theirs {
        return Err(CallError::WrongFingerprint);
    }
    Ok(())
}

/// Whether a signal that says it was sent at `sent_ms` is acted on at `now`.
pub fn fresh(now: u64, sent_ms: u64) -> bool {
    now.abs_diff(sent_ms) <= FRESH_MS
}

/// The envelope a signal belongs in.
pub fn kind_of(what: &CallWhat) -> Kind {
    match what {
        CallWhat::Offer(_) => Kind::CallOffer,
        CallWhat::Answer(_) => Kind::CallAnswer,
        _ => Kind::Call,
    }
}

/// GLARE: two accounts offer each other at once (each calls the other in
/// one conversation; or two members of a group call each offer the other a
/// connection). THE OFFER OF THE LOWER ACCOUNT STANDS: the higher account
/// drops its own and answers; the lower ignores the other's. Whether
/// `mine` (this device's offer) stands against one of `theirs`.
pub fn my_offer_stands(mine: Account, theirs: Account) -> bool {
    mine < theirs
}
