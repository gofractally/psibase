//! A group's membership: a state folded from a log of signed operations.
//!
//! Create is seq 0 and makes its author the admin and a member; the
//! members it names are the OTHERS, and it may name nobody (a group of its
//! creator alone, to which people are added later). Any
//! member may Add (up to the cap), Rename and set or take away the group's
//! Picture (as with the name: whoever is in the group may dress it, and
//! the log says who did); only the admin may Remove
//! others; anyone may Leave (the admin leaving passes admin to the
//! longest-standing member). An operation is applied only if its seq is
//! the next, its `prev` is the hash of the one before, its author is a
//! member at that point and its signature verifies under the author's
//! pinned key.
//!
//! Two operations for the same seq after the same predecessor: the
//! admin's stands over another member's; otherwise the one with the
//! smaller SHA-256. Whatever followed the one that lost is dropped, and
//! its authors issue it again. Every device applies the same rule, so two
//! devices that have seen the same operations hold the same log whatever
//! the order they arrived in.

use crate::conv;
use crate::keys::{digest, verify_digest, Identity, Key};
use crate::wire::{
    self, Account, Op, PictureRef, SignedOp, What, MAX_GROUP_NAME, MAX_MEMBERS, MAX_PICTURE_BYTES,
    PICTURE_MIMES,
};
use crate::Id;

pub const DOMAIN_OP: &[u8] = b"psibase chat/1/op";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupError {
    /// The operation is of another group.
    WrongGroup,
    /// Its seq is beyond the next: operations before it are missing.
    Gap,
    /// Its `prev` is not the hash of the operation before it.
    PrevMismatch,
    /// Another operation stands at this seq: the author issues it again.
    LostFork,
    /// The first operation is not a Create, a later one is, or the group's
    /// id is not derived from the creator and the salt.
    BadCreate,
    /// The author is not a member at that point.
    NotMember,
    /// Only the admin removes others.
    NotAdmin,
    /// No pinned key for the author at that version.
    UnknownKey,
    BadSignature,
    /// More than 32 members.
    Full,
    /// An empty or repeated member list, adding a member, removing a
    /// non-member or oneself, a name over its bound, or a picture that is
    /// over its bound, of no kind a picture may be, or half "none".
    Invalid,
    /// `fold` of an empty log.
    Empty,
}

/// What `apply` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    /// Appended. `audience`: the members before and after, to whom the
    /// operation is sent.
    New { audience: Vec<Account> },
    /// It took the place of the operation at its seq; `dropped` is that
    /// operation and all that followed it.
    Replaced {
        dropped: Vec<SignedOp>,
        audience: Vec<Account>,
    },
    /// Already in the log.
    Duplicate,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct State {
    name: String,
    /// In the order they joined.
    members: Vec<Account>,
    admin: Option<Account>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    id: Id,
    log: Vec<SignedOp>,
    hashes: Vec<[u8; 32]>,
    state: State,
}

/// SHA-256(pssz(SignedOp)): the `prev` of the next operation, and what
/// decides between two operations for one seq. Panics for an operation over
/// its wire bounds (one that was unpacked, or that `apply` took, never is).
pub fn op_hash(op: &SignedOp) -> [u8; 32] {
    digest(b"", &wire::pack(op).expect("a SignedOp within its bounds"))
}

/// What the author signs:
/// SHA-256("psibase chat/1/op" | pssz(SignedOp with sig zeroed)), so the
/// signature covers the author and its key version with the operation.
pub fn signed_digest(op: &SignedOp) -> Option<[u8; 32]> {
    let mut unsigned = op.clone();
    unsigned.sig = [0u8; 64];
    Some(digest(DOMAIN_OP, &wire::pack(&unsigned).ok()?))
}

fn distinct(list: &[Account]) -> bool {
    list.iter().enumerate().all(|(i, a)| !list[..i].contains(a))
}

/// The rules: the state after `op`, signature aside.
fn transition(id: &Id, state: &State, op: &SignedOp) -> Result<State, GroupError> {
    let by = op.by;
    if op.op.group != *id {
        return Err(GroupError::WrongGroup);
    }
    let mut next = state.clone();
    match &op.op.what {
        What::Create(create) => {
            if op.op.seq != 0 || conv::group(by, &create.salt) != *id {
                return Err(GroupError::BadCreate);
            }
            if create.name.len() > MAX_GROUP_NAME
                || !distinct(&create.members)
                || create.members.contains(&by)
            {
                return Err(GroupError::Invalid);
            }
            if create.members.len() + 1 > MAX_MEMBERS {
                return Err(GroupError::Full);
            }
            next.name = create.name.clone();
            next.members = vec![by];
            next.members.extend_from_slice(&create.members);
            next.admin = Some(by);
            return Ok(next);
        }
        _ if op.op.seq == 0 => return Err(GroupError::BadCreate),
        _ => {}
    }
    if !state.members.contains(&by) {
        return Err(GroupError::NotMember);
    }
    match &op.op.what {
        What::Create(_) => unreachable!(),
        What::Add(add) => {
            if add.members.is_empty()
                || !distinct(&add.members)
                || add.members.iter().any(|a| state.members.contains(a))
            {
                return Err(GroupError::Invalid);
            }
            if state.members.len() + add.members.len() > MAX_MEMBERS {
                return Err(GroupError::Full);
            }
            next.members.extend_from_slice(&add.members);
        }
        What::Remove(remove) => {
            if state.admin != Some(by) {
                return Err(GroupError::NotAdmin);
            }
            if remove.members.is_empty()
                || !distinct(&remove.members)
                || remove.members.contains(&by)
                || remove.members.iter().any(|a| !state.members.contains(a))
            {
                return Err(GroupError::Invalid);
            }
            next.members.retain(|a| !remove.members.contains(a));
        }
        What::Leave => {
            next.members.retain(|a| *a != by);
            if state.admin == Some(by) {
                next.admin = next.members.first().copied();
            }
        }
        What::Rename(rename) => {
            if rename.name.len() > MAX_GROUP_NAME {
                return Err(GroupError::Invalid);
            }
            next.name = rename.name.clone();
        }
        What::Picture(picture) => {
            let valid = if picture.is_none() {
                *picture == PictureRef::none()
            } else {
                picture.size as usize <= MAX_PICTURE_BYTES
                    && PICTURE_MIMES.contains(&picture.mime.as_str())
            };
            if !valid {
                return Err(GroupError::Invalid);
            }
            // (Which picture it is, is read from the log: `Group::picture`.)
        }
    }
    Ok(next)
}

fn audience(before: &State, after: &State) -> Vec<Account> {
    let mut all = before.members.clone();
    for a in &after.members {
        if !all.contains(a) {
            all.push(*a);
        }
    }
    all
}

impl Group {
    /// A group nothing is known of yet but its id.
    pub fn new(id: Id) -> Group {
        Group {
            id,
            log: Vec::new(),
            hashes: Vec::new(),
            state: State::default(),
        }
    }

    pub fn id(&self) -> &Id {
        &self.id
    }
    /// The members, in the order they joined.
    pub fn members(&self) -> &[Account] {
        &self.state.members
    }
    pub fn is_member(&self, account: Account) -> bool {
        self.state.members.contains(&account)
    }
    pub fn admin(&self) -> Option<Account> {
        self.state.admin
    }
    pub fn name(&self) -> &str {
        &self.state.name
    }
    /// The operation that set the group's picture as it is now: the last
    /// `Picture` of the log, unless that one took it away. None: the group
    /// has no picture (a view draws its generated one).
    pub fn picture_op(&self) -> Option<&SignedOp> {
        self.log
            .iter()
            .rev()
            .find(|op| matches!(op.op.what, What::Picture(_)))
            .filter(|op| self.picture_of(op).is_some())
    }
    fn picture_of<'a>(&self, op: &'a SignedOp) -> Option<&'a PictureRef> {
        match &op.op.what {
            What::Picture(picture) if !picture.is_none() => Some(picture),
            _ => None,
        }
    }
    /// The group's picture: its hash, kind and size. The bytes are whatever has that hash.
    pub fn picture(&self) -> Option<&PictureRef> {
        self.picture_op().and_then(|op| self.picture_of(op))
    }
    /// Whether an operation of the log names `bytes` as a picture of the group (the current one, or an earlier).
    pub fn names_picture(&self, bytes: &[u8]) -> bool {
        self.log
            .iter()
            .any(|op| matches!(&op.op.what, What::Picture(picture) if picture.names(bytes)))
    }
    /// The seq and the hash of the last operation.
    pub fn head(&self) -> Option<(u32, [u8; 32])> {
        self.hashes
            .last()
            .map(|h| ((self.hashes.len() - 1) as u32, *h))
    }
    /// The whole log: what an Add sends to the new member.
    pub fn log(&self) -> &[SignedOp] {
        &self.log
    }

    fn hash_before(&self, seq: usize) -> [u8; 32] {
        if seq == 0 {
            [0u8; 32]
        } else {
            self.hashes[seq - 1]
        }
    }

    /// The state after the first `seq` operations of the log.
    fn state_at(&self, seq: usize) -> State {
        if seq == self.log.len() {
            return self.state.clone();
        }
        let mut state = State::default();
        for op in &self.log[..seq] {
            state =
                transition(&self.id, &state, op).expect("the log holds applied operations only");
        }
        state
    }

    /// Applies one operation. `key_of(account, version)` is the pinned
    /// sign key of an account at a version of its key row.
    pub fn apply(
        &mut self,
        op: &SignedOp,
        key_of: impl Fn(Account, u32) -> Option<Key>,
    ) -> Result<Applied, GroupError> {
        if op.op.group != self.id {
            return Err(GroupError::WrongGroup);
        }
        let seq = op.op.seq as usize;
        if seq > self.log.len() {
            return Err(GroupError::Gap);
        }
        let signed = signed_digest(op).ok_or(GroupError::Invalid)?;
        let hash = op_hash(op);
        if seq < self.log.len() && self.hashes[seq] == hash {
            return Ok(Applied::Duplicate);
        }
        if op.op.prev != self.hash_before(seq) {
            return Err(GroupError::PrevMismatch);
        }
        let before = self.state_at(seq);
        let after = transition(&self.id, &before, op)?;
        let key = key_of(op.by, op.by_version).ok_or(GroupError::UnknownKey)?;
        if !verify_digest(&key, &signed, &op.sig) {
            return Err(GroupError::BadSignature);
        }
        let audience = audience(&before, &after);
        if seq == self.log.len() {
            self.log.push(op.clone());
            self.hashes.push(hash);
            self.state = after;
            return Ok(Applied::New { audience });
        }
        // Another operation stands at this seq, after the same predecessor.
        let standing = &self.log[seq];
        let new_admin = before.admin == Some(op.by);
        let standing_admin = before.admin == Some(standing.by);
        let wins = if new_admin != standing_admin {
            new_admin
        } else {
            hash < self.hashes[seq]
        };
        if !wins {
            return Err(GroupError::LostFork);
        }
        let dropped = self.log.split_off(seq);
        self.hashes.truncate(seq);
        self.log.push(op.clone());
        self.hashes.push(hash);
        self.state = after;
        Ok(Applied::Replaced { dropped, audience })
    }

    /// Authors the next operation of this group (the first, a Create, on
    /// a group made with `new(conv::group(by, salt))`). It is not applied:
    /// the author applies it as every receiver does.
    pub fn make_op(
        &self,
        identity: &Identity,
        by: Account,
        by_version: u32,
        at_ms: u64,
        what: What,
    ) -> SignedOp {
        let op = Op {
            group: self.id,
            seq: self.log.len() as u32,
            prev: self.hash_before(self.log.len()),
            at_ms,
            what,
        };
        sign_op(identity, op, by, by_version)
    }
}

/// Signs an operation as it is.
pub fn sign_op(identity: &Identity, op: Op, by: Account, by_version: u32) -> SignedOp {
    let mut signed = SignedOp {
        op,
        by,
        by_version,
        sig: [0u8; 64],
    };
    if let Some(digest) = signed_digest(&signed) {
        signed.sig = identity.sign_digest(&digest);
    }
    signed
}

/// The group of a whole log, from its Create on. Every operation must
/// apply as new.
pub fn fold(
    log: &[SignedOp],
    key_of: impl Fn(Account, u32) -> Option<Key>,
) -> Result<Group, GroupError> {
    let first = log.first().ok_or(GroupError::Empty)?;
    let mut group = Group::new(first.op.group);
    for op in log {
        match group.apply(op, &key_of)? {
            Applied::New { .. } => {}
            Applied::Replaced { .. } => return Err(GroupError::LostFork),
            Applied::Duplicate => return Err(GroupError::Invalid),
        }
    }
    Ok(group)
}
