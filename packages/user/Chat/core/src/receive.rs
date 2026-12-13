//! The receive rules: one pure function for every incoming `Sealed`,
//! whatever carried it.
//!
//! Nothing is returned as accepted unless: the signature verifies under
//! the PINNED key of `from` at `from_version`; this account's own slot
//! opens; the message is in a conversation `from` may write to at this
//! device's membership state; and its id was not seen before from that
//! sender (a second copy is `Duplicate`, to be dropped silently).
//!
//! TWO STEPS, because the slot is opened by the account's vault and not
//! here: [`check`] (the signature, then this account's slot: what the
//! vault is asked) and [`finish`] (with the vault's secret: the content
//! and the rules). THE SIGNATURE IS VERIFIED BEFORE THE VAULT IS ASKED
//! ANYTHING: mail that is not from who it says costs its reader nothing
//! but a verification.

use crate::conv;
use crate::group;
use crate::keys::PinnedKey;
use crate::seal::{self, Kind, MySlot, OpenError};
use crate::wire::{Account, Body, Message, Sealed};
use crate::Id;

/// What this device knows of a conversation id and an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Membership {
    /// Not a group: a 1:1 conversation this device has. (The rule for one
    /// is checked here whatever the lookup says.)
    Dm,
    /// A group this device has the log of; whether the account is a
    /// member at the log's head.
    Group(bool),
    /// Nothing known under this id.
    Unknown,
}

/// What the plugin's store answers for the receive rules.
pub trait Lookup {
    /// The pinned keys of an account; none: never seen (read the chain, pin, and call again).
    fn pin(&self, account: Account) -> Option<PinnedKey>;
    /// The pinned keys of an account at a version of its roots, for
    /// membership operations (which may be older than the current pin).
    fn pin_at(&self, account: Account, version: u32) -> Option<PinnedKey> {
        self.pin(account).filter(|p| p.version == version)
    }
    fn membership(&self, conv: &Id, account: Account) -> Membership;
    /// Whether a message with this id from this sender was accepted before.
    fn seen(&self, from: Account, id: &Id) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// No pinned key for the sender: read its chain row, pin it, call again.
    UnknownSender,
    /// Signature, key version, slot, AEAD or format: see the error.
    /// `WrongKeyVersion`: read the sender's chain row again.
    Open(OpenError),
    /// A 1:1 message whose conversation is not the one of this account and the sender.
    WrongConversation,
    /// A group message from an account that is not a member at this
    /// device's log head. (It may be one after operations not yet
    /// received: the caller may keep the envelope and try again.)
    NotMember,
    /// A group this device has no log of, and the message does not carry one.
    UnknownConversation,
    /// `Own` from another account, or outside the account's own conversation.
    NotOwn,
    /// Membership operations of another group than the message's
    /// conversation, or none.
    BadOps,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    Accepted(Message),
    Duplicate,
    Rejected(Reject),
}

/// THE FIRST STEP for one incoming envelope for account `me`: its sender
/// has pinned keys here, its signature verifies under them, and it has a
/// slot for this account. What the account's vault is then asked.
pub fn check(
    me: Account,
    sealed: &Sealed,
    lookup: &impl Lookup,
    kind: Kind,
) -> Result<MySlot, Reject> {
    let sender = lookup.pin(sealed.from).ok_or(Reject::UnknownSender)?;
    seal::check(me, sealed, &sender, kind).map_err(Reject::Open)
}

/// THE SECOND STEP, with the secret the vault gave for the slot that
/// [`check`] answered: the content is opened and every rule is run.
///
/// For an accepted `Body::Group` the caller applies the operations with
/// `Group::apply`, which checks each; this function only decides whether
/// the sender may bring them.
pub fn finish(
    me: Account,
    sealed: &Sealed,
    slot: &MySlot,
    secret: &[u8; 32],
    lookup: &impl Lookup,
) -> Received {
    match rules(me, sealed, slot, secret, lookup) {
        Ok(Some(message)) => Received::Accepted(message),
        Ok(None) => Received::Duplicate,
        Err(reject) => Received::Rejected(reject),
    }
}

fn rules(
    me: Account,
    sealed: &Sealed,
    slot: &MySlot,
    secret: &[u8; 32],
    lookup: &impl Lookup,
) -> Result<Option<Message>, Reject> {
    let from = sealed.from;
    let message = seal::finish(sealed, slot, secret).map_err(Reject::Open)?;
    if lookup.seen(from, &message.id) {
        return Ok(None);
    }
    let conv = &message.conv;
    // The 1:1 conversations this envelope can belong to: mine with the
    // sender; or, for a copy of what another device of mine sent, mine
    // with an account it was sealed to (the slots are signed).
    let is_dm = if from == me {
        sealed.slots.iter().any(|s| *conv == conv::dm(me, s.to))
    } else {
        *conv == conv::dm(me, from)
    };
    match &message.body {
        Body::Own(_) => {
            if from != me || *conv != conv::dm(me, me) {
                return Err(Reject::NotOwn);
            }
        }
        Body::Intro(_) => {
            // To oneself only from oneself: dm(me, me) is dm(me, from) only then.
            if *conv != conv::dm(me, from) {
                return Err(Reject::WrongConversation);
            }
        }
        Body::Call(_) => {
            // A call's signal: of the conversation of the two, or of a
            // group both are members of here. From the account's own
            // other device (the call was taken there): of dm(me, me).
            if from == me {
                if *conv != conv::dm(me, me) {
                    return Err(Reject::NotOwn);
                }
            } else if *conv != conv::dm(me, from) {
                match (lookup.membership(conv, from), lookup.membership(conv, me)) {
                    (Membership::Group(true), Membership::Group(true)) => {}
                    (Membership::Group(_), Membership::Group(_)) => return Err(Reject::NotMember),
                    _ => return Err(Reject::UnknownConversation),
                }
            }
        }
        Body::Group(ops) => {
            if ops.ops.is_empty() || ops.ops.iter().any(|op| op.op.group != *conv) {
                return Err(Reject::BadOps);
            }
            match lookup.membership(conv, from) {
                Membership::Group(true) => {}
                // Not a member here, or no log here: the operations must
                // be a whole log, from its Create, in which the sender is
                // or was a member.
                _ => {
                    if is_dm {
                        return Err(Reject::BadOps);
                    }
                    if !was_member(&ops.ops, from, lookup) {
                        return Err(match lookup.membership(conv, from) {
                            Membership::Group(_) => Reject::NotMember,
                            _ => Reject::UnknownConversation,
                        });
                    }
                }
            }
        }
        Body::Picture(picture) => {
            // The operation is the caller's to apply, the bytes the
            // caller's to check against it: here, only whether the sender
            // may bring them. A member of the group as it is here; from
            // anybody else it waits for the group's log.
            if picture.op.op.group != *conv || is_dm {
                return Err(Reject::BadOps);
            }
            match lookup.membership(conv, from) {
                Membership::Group(true) => {}
                Membership::Group(false) => return Err(Reject::NotMember),
                _ => return Err(Reject::UnknownConversation),
            }
        }
        Body::Text(_) | Body::React(_) | Body::Receipt(_) | Body::Missed(_) => {
            if !is_dm {
                match lookup.membership(conv, from) {
                    Membership::Group(true) => {}
                    Membership::Group(false) => return Err(Reject::NotMember),
                    Membership::Dm => return Err(Reject::WrongConversation),
                    Membership::Unknown => {
                        // A 1:1 id is derived: an id that is not this
                        // pair's is a group not known here, or a lie.
                        return Err(Reject::UnknownConversation);
                    }
                }
            }
        }
    }
    Ok(Some(message))
}

/// Whether `ops` is a valid log from its Create on in which `account` is
/// a member at some point.
fn was_member(ops: &[crate::wire::SignedOp], account: Account, lookup: &impl Lookup) -> bool {
    let mut group = group::Group::new(ops[0].op.group);
    let mut was = false;
    for op in ops {
        match group.apply(op, |a, v| lookup.pin_at(a, v)) {
            Ok(group::Applied::New { audience }) => was |= audience.contains(&account),
            _ => return false,
        }
    }
    was
}
