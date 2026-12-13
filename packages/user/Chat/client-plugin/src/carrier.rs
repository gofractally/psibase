//! Carriers: what takes a sealed message to its recipients.
//!
//! Everything above this file makes a packed `Sealed`, keeps it in the
//! outbox ([`crate::store::OutRow`], the table `Outbox`) and asks here
//! which carrier takes it. What became of it comes back to the engine:
//! from the mailbox through [`crate::engine::carried`] (`sending` ->
//! `sent`, or `failed`), from a channel through `engine::acked` (an
//! account has it: `delivered` when all have) and `engine::unacked`.
//!
//! TWO CARRIERS, and [`route`] is the policy, the only place that chooses:
//!
//! - THE DIRECT CHANNELS ([`Route::Direct`], `crate::direct`): where EVERY
//!   account the message goes to has a verified channel to at least one of
//!   its devices, the envelope goes over those channels as frames (parts
//!   above 16 KiB, up to 256 KiB), with no transaction. Each account's
//!   `Ack` moves the line (`engine::acked`); an account that did not
//!   acknowledge within ten seconds, or whose channel closed, is sent the
//!   SAME envelope by the mailbox (`engine::unacked`; the receiver drops the
//!   second copy by its id). (A group goes direct only when all of its
//!   other members are connected: a message is never split between the
//!   two carriers when it is first sent.)
//! - THE CHAIN'S MAILBOX ([`Route::Mailbox`]): `chat::send(to, ttl 0,
//!   body)`, one action per 32 recipients, added to the transaction
//!   `engine::flush` builds. A `Sealed` over the mailbox's 16 KiB waits
//!   ([`Route::Wait`]) and is offered again by `engine::offer_waiting`
//!   when a channel is verified.

use crate::store::OutRow;
use chat_core::wire::Account;
use chat_wire::limits::{MAX_BODY, MAX_RECIPIENTS};

/// Which carrier takes a message now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// The chain's mailbox.
    Mailbox,
    /// The verified direct channels of its recipients.
    Direct,
    /// None can: it waits, and this is why, for the user.
    Wait(String),
}

/// What became of a message the mailbox took. (A direct channel's `Ack` is `engine::acked`.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Carried {
    /// It is on its way (the chain has it).
    Sent,
    /// The carrier refused it: why.
    Failed(String),
}

/// The policy.
/// `direct`: every account it goes to has a verified channel now.
pub fn route(out: &OutRow, direct: bool) -> Route {
    if direct && out.bytes.len() <= chat_core::wire::MAX_SEALED + 64 {
        return Route::Direct;
    }
    if out.bytes.len() > MAX_BODY {
        return Route::Wait(format!(
            "waits for a direct connection: {} bytes is more than the mailbox's {MAX_BODY}",
            out.bytes.len()
        ));
    }
    Route::Mailbox
}

/// The mailbox's actions for one message: `(method, packed arguments)` of
/// the service `chat`. More than 32 recipients are two `send`s of the same
/// envelope.
pub fn mailbox(out: &OutRow) -> Vec<(&'static str, Vec<u8>)> {
    out.to
        .chunks(MAX_RECIPIENTS)
        .map(|to| ("send", send_args(to, &out.bytes)))
        .collect()
}

/// `send(to, ttl, body)`: a ttl of 0 is the service's default, 30 days.
pub fn send_args(to: &[Account], body: &[u8]) -> Vec<u8> {
    psio::to_pssz(&(to.to_vec(), 0u32, body.to_vec()))
}

/// `ack(ids)`
pub fn ack_args(ids: &[u64]) -> Vec<u8> {
    psio::to_pssz(&(ids.to_vec(),))
}

/// `setKeys(expectVersion, encKey, signKey)`
pub fn set_keys_args(expect: u32, enc: &[u8], sign: &[u8]) -> Vec<u8> {
    psio::to_pssz(&(expect, enc.to_vec(), sign.to_vec()))
}

/// `signal(to, data)`: the fallback introducer, one event to one account's connected pages.
pub fn signal_args(to: Account, data: &[u8]) -> Vec<u8> {
    psio::to_pssz(&(vec![to], data.to_vec()))
}
