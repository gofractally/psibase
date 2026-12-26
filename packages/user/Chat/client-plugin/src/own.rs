//! TWO DEVICES OF ONE ACCOUNT, both open, with a verified channel between
//! them (`crate::direct`): what each holds, as sets of 16-byte ids, so that
//! each asks the other for what it lacks (`chat_core::recon`).
//!
//! Each device asks; neither pushes. For every space a device sends a
//! `summary` (the call `sync`); the other answers `have` with the ids it
//! holds where its own summary differs, and with an empty list where the
//! two are the same; the asker then sends `want` (the call `fetch`) for the
//! ids it lacks and is sent them AS THEY ARE KEPT: the original sealed
//! envelopes (`mail`), which go through the same receive rules as mail from
//! anywhere, and state entries (`state`), which merge. Both devices do
//! this, so both end with the union. After that every change goes to the
//! other device as it happens (`direct::push_own`, `direct::push_state`).
//!
//! THE SPACES (`wire::Space`):
//! - `SPACE_CONVS`: the conversations' ids. Nothing is fetched in it: it
//!   tells a device which conversations the other has, so that it asks
//!   about those too (a conversation it lacks is made by what it then gets).
//! - `SPACE_GROUPS`: one id for each group, of the group and the head of
//!   its signed log. Asking for one is asking for that log (and the group's
//!   picture), sent as mail of the account to itself.
//! - `SPACE_STATE` of a conversation (zero: of none): the digests of the
//!   state entries about it: what was read and when (`seen/`), drafts,
//!   accepted and declined requests, what was deleted, knocks.
//! - `SPACE_MESSAGES` of a conversation: the ids of its texts and missed
//!   calls that are not deleted here.
//!
//! WHAT DOES NOT CROSS by reconciliation (it does while both are open, as
//! it happens): reactions, and the delivered and read marks of the user's
//! own messages: they are not kept as envelopes. A message that arrives
//! this way is appended where the conversation ends on this device, oldest
//! first; it is not put in among newer ones by its time.

use crate::engine::{self, with};
use crate::store::{self, code, CHUNK};
use chat_core::keys::digest;
use chat_core::label::Label;
use chat_core::state::entry_digest;
use chat_core::wire::{self, Body, GroupOps, GroupPicture, Message, Space, What};
use chat_core::{Id, Identity};
use psibase_client_plugin::{self as pcp, Result};
use std::collections::BTreeSet;

fn first16(hash: [u8; 32]) -> Id {
    let mut id = [0u8; 16];
    id.copy_from_slice(&hash[..16]);
    id
}

/// The id a group is reconciled by: of the group and the head of its log.
fn group_id(conv: &Id, head: &[u8; 32]) -> Id {
    first16(digest(Label::GroupHead, &[&conv[..], &head[..]].concat()))
}

fn groups() -> Vec<(Id, Id)> {
    with(|core| {
        core.groups
            .iter()
            .filter(|(conv, _)| core.convs.contains_key(*conv))
            .filter_map(|(conv, group)| {
                group.head().map(|(_, head)| (*conv, group_id(conv, &head)))
            })
            .collect()
    })
}

/// The messages of a conversation that are lines of their own (texts and
/// missed calls), newest first: `(id, deleted)`.
async fn lines(identity: &Identity, conv: &Id) -> Result<Vec<(Id, bool)>> {
    let count = with(|core| core.convs.get(conv).map_or(0, |row| row.count));
    let mut all = Vec::new();
    for n in (0..count.div_ceil(CHUNK)).rev() {
        let chunk = engine::read_chunk(identity, conv, n).await?;
        all.extend(
            chunk
                .messages
                .iter()
                .rev()
                .filter(|msg| msg.kind == code::TEXT || msg.kind == code::MISSED)
                .map(|msg| (msg.id, msg.deleted)),
        );
    }
    Ok(all)
}

/// The ids this device holds in a space, newest first.
pub async fn ids(identity: &Identity, space: Space) -> Result<Vec<Id>> {
    Ok(match space.kind {
        wire::SPACE_CONVS => with(|core| core.convs.keys().copied().collect()),
        wire::SPACE_GROUPS => groups().into_iter().map(|(_, id)| id).collect(),
        wire::SPACE_STATE => with(|core| {
            let Some(state) = core.state.as_ref() else {
                return Vec::new();
            };
            let mut entries: Vec<&wire::Entry> = state
                .entries()
                .filter(|entry| engine::conv_of_key(&entry.key) == space.conv)
                .collect();
            entries.sort_by(|a, b| b.lamport.cmp(&a.lamport).then(a.key.cmp(&b.key)));
            entries.into_iter().map(entry_digest).collect()
        }),
        wire::SPACE_MESSAGES => lines(identity, &space.conv)
            .await?
            .into_iter()
            .filter(|(_, deleted)| !deleted)
            .map(|(id, _)| id)
            .collect(),
        _ => Vec::new(),
    })
}

/// The spaces to ask about once the other device said which conversations
/// it has: the groups' logs first (a group's messages need its log), then,
/// for every conversation either device has, its state and then its
/// messages (what was deleted or read is known before the messages come).
pub fn spaces(theirs: &[Id]) -> Vec<Space> {
    let mut convs: BTreeSet<Id> = with(|core| core.convs.keys().copied().collect());
    convs.extend(theirs.iter().copied());
    convs.remove(&[0; 16]);
    let mut all = vec![
        Space {
            kind: wire::SPACE_GROUPS,
            conv: [0; 16],
        },
        Space {
            kind: wire::SPACE_STATE,
            conv: [0; 16],
        },
    ];
    for conv in convs {
        all.push(Space {
            kind: wire::SPACE_STATE,
            conv,
        });
        all.push(Space {
            kind: wire::SPACE_MESSAGES,
            conv,
        });
    }
    all
}

/// Of the ids the other device holds in a space, those this one lacks, in
/// the order to ask for them (messages: oldest first).
pub async fn lacking(identity: &Identity, space: Space, theirs: &[Id]) -> Result<Vec<Id>> {
    Ok(match space.kind {
        wire::SPACE_GROUPS => {
            let mine: BTreeSet<Id> = groups().into_iter().map(|(_, id)| id).collect();
            theirs
                .iter()
                .copied()
                .filter(|id| !mine.contains(id))
                .collect()
        }
        wire::SPACE_STATE => with(|core| {
            theirs
                .iter()
                .copied()
                .filter(|digest| {
                    core.state
                        .as_ref()
                        .is_some_and(|state| state.entry(digest).is_none())
                })
                .collect()
        }),
        wire::SPACE_MESSAGES => {
            // (What is here, deleted or not, is not asked for; nor what the state says was deleted.)
            let mine: BTreeSet<Id> = lines(identity, &space.conv)
                .await?
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            let mut lacking: Vec<Id> = theirs
                .iter()
                .copied()
                .filter(|id| {
                    !mine.contains(id) && !with(|core| core.flag(&engine::del_key(&space.conv, id)))
                })
                .collect();
            lacking.reverse();
            lacking
        }
        _ => Vec::new(),
    })
}

/// The sealed envelope of a message of a conversation, as it was kept.
pub async fn envelope(identity: &Identity, conv: &Id, id: &Id) -> Result<Option<Vec<u8>>> {
    let Some(msg) = engine::find(identity, conv, id)
        .await?
        .filter(|msg| !msg.deleted)
    else {
        return Ok(None);
    };
    Ok(
        store::get::<store::Env>(identity, &store::key_env(msg.from, id))
            .await?
            .filter(|bytes| !bytes.is_empty()),
    )
}

/// The group with this reconciliation id, as mail of the account to
/// itself: its whole signed log (128 operations to a message) and then its
/// picture, if its bytes are here. The other device applies each operation
/// as any receiver does.
pub async fn group_mails(identity: &Identity, id: &Id) -> Result<Option<Vec<Vec<u8>>>> {
    let Some((conv, _)) = groups().into_iter().find(|(_, held)| held == id) else {
        return Ok(None);
    };
    let Some((log, picture)) = with(|core| {
        core.groups
            .get(&conv)
            .map(|group| (group.log().to_vec(), group.picture_op().cloned()))
    }) else {
        return Ok(None);
    };
    let mut bodies: Vec<Body> = log
        .chunks(wire::MAX_OPS)
        .map(|ops| Body::Group(GroupOps { ops: ops.to_vec() }))
        .collect();
    if let Some(op) = picture {
        if let What::Picture(named) = &op.op.what {
            if let Some(row) = engine::picture_bytes(identity, &conv, &named.hash).await? {
                bodies.push(Body::Picture(GroupPicture {
                    op: op.clone(),
                    bytes: row.bytes,
                }));
            }
        }
    }
    let mut mails = Vec::new();
    for body in bodies {
        let message = Message {
            id: crate::rand::bytes::<16>()?,
            conv,
            sent_ms: pcp::now_ms(),
            body,
        };
        mails.push(engine::seal_packed(identity, &[], &message)?);
    }
    Ok(Some(mails))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_core::keys::sha256;

    /// By the label's text as it is written here, and SHA-256.
    #[test]
    fn a_groups_reconcile_id_is_under_a_label_of_its_own() {
        let (conv, head) = ([3u8; 16], [4u8; 32]);
        let input = [&b"psibase chat/1/head-of-group"[..], &conv, &head].concat();
        assert_eq!(group_id(&conv, &head)[..], sha256(&input)[..16]);
    }
}
