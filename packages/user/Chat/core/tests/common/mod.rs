#![allow(dead_code)]
//! What the tests share. A PERSON HERE HAS A VAULT ([`Who`]): the tests
//! make key roots from a vault secret and use their private half to sign
//! and to answer a slot's secret, which is what an account's vault does
//! (`host::app_sign`, `host::app_decap`) and what no code of the crate
//! itself does.
use chat_core::clear;
use chat_core::group::{self, Group};
use chat_core::hello;
use chat_core::keys::{self, PinnedKey, Sig, ToSign};
use chat_core::receive::{self, Lookup, Membership, Received};
use chat_core::seal::{self, Kind, MySlot, OpenError, SealError};
use chat_core::wire::{
    Account, Body, Knock, Message, Op, Proof, RoomLine, Sealed, SignedHello, SignedOp, Text,
    Welcome, What,
};
use chat_core::Id;
use psibase_app_keys as app_keys;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// The network's id in these tests.
pub const CHAIN: [u8; 32] = [0xC4; 32];

pub struct Who {
    pub account: Account,
    pub version: u32,
    /// The vault secret the account's roots are made from.
    p: [u8; 32],
    chain: [u8; 32],
}

impl Who {
    /// The vault of `account` with the secret `p`, whose roots are at `version`, on the network `chain`.
    pub fn of(account: Account, version: u32, p: [u8; 32], chain: [u8; 32]) -> Who {
        Who {
            account,
            version,
            p,
            chain,
        }
    }
    fn root(&self, kind: u8) -> app_keys::Xprv {
        app_keys::root_private(&self.p, &self.chain, self.account, kind).unwrap()
    }
    fn secret_key(&self, kind: u8) -> [u8; 32] {
        app_keys::app_private(&self.root(kind), keys::app()).unwrap()
    }
    /// The account's keys in Chat as anybody derives them from its published roots.
    pub fn pin(&self) -> PinnedKey {
        let public =
            |kind| app_keys::app_public(&self.root(kind).public().unwrap(), keys::app()).unwrap();
        PinnedKey {
            account: self.account,
            version: self.version,
            enc: public(app_keys::KIND_ENC),
            sign: public(app_keys::KIND_SIG),
            chain: self.chain,
        }
    }
    /// THE VAULT SIGNS.
    pub fn sign(&self, what: &ToSign) -> Sig {
        app_keys::sign_for(
            &self.secret_key(app_keys::KIND_SIG),
            &self.pin().scope(),
            &what.context,
            &what.digest,
        )
        .unwrap()
    }
    /// THE VAULT ANSWERS a box's secret: for a one-time key and a context.
    pub fn decap(&self, eph: &[u8; 33], context: &[u8]) -> [u8; 32] {
        app_keys::decapsulate(
            &self.secret_key(app_keys::KIND_ENC),
            &self.pin().scope(),
            context,
            eph,
        )
        .unwrap()
    }
    pub fn secret(&self, slot: &MySlot) -> [u8; 32] {
        self.decap(&slot.eph, &slot.context)
    }
    /// THE VAULT ANSWERS the account's own secret in Chat for a context (`host::app_secret`).
    pub fn app_secret(&self, context: &[u8]) -> [u8; 32] {
        app_keys::app_secret(&self.root(app_keys::KIND_ENC), &self.pin().scope(), context).unwrap()
    }
    /// The device's store key: the vault's secret for its context.
    pub fn store_key(&self) -> keys::StoreKey {
        keys::StoreKey::from_secret(&self.app_secret(keys::STORE_CONTEXT))
    }
    pub fn own_key(&self) -> [u8; 32] {
        self.app_secret(keys::OWN_CONTEXT)
    }
    /// Another device of the account: the same passkey, so the same vault secret.
    pub fn other_device(&self) -> Who {
        Who {
            account: self.account,
            version: self.version,
            p: self.p,
            chain: self.chain,
        }
    }
    /// The same person on another network.
    pub fn on_chain(&self, chain: [u8; 32]) -> Who {
        Who {
            account: self.account,
            version: self.version,
            p: self.p,
            chain,
        }
    }
    /// SOMEBODY ELSE'S VAULT in the name of `account` at `version`: what a
    /// forger has (its own secret; not the keys the account published).
    pub fn claiming(&self, account: Account, version: u32) -> Who {
        Who {
            account,
            version,
            p: self.p,
            chain: self.chain,
        }
    }
    /// The same keys said to be of another version of the account's roots.
    pub fn at_version(&self, version: u32) -> Who {
        Who {
            account: self.account,
            version,
            p: self.p,
            chain: self.chain,
        }
    }
    /// The same account after its roots were replaced (another passkey): the next version.
    pub fn replaced(&self, n: u8) -> Who {
        Who {
            account: self.account,
            version: self.version + 1,
            p: [n; 32],
            chain: self.chain,
        }
    }
}

/// A person: vault secret [n; 32], account 1000 + n, roots at version 1.
pub fn who(n: u8) -> Who {
    Who {
        account: 1000 + n as u64,
        version: 1,
        p: [n; 32],
        chain: CHAIN,
    }
}

/// `seal::seal` and the sender's signature: mail.
pub fn seal(
    by: &Who,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; 64],
) -> Result<Sealed, SealError> {
    seal_as(by, recipients, message, random, Kind::Mail)
}

/// (Hidden: padded to its bucket, as everything is unless its sender chose otherwise for the chain.)
pub fn seal_as(
    by: &Who,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; 64],
    kind: Kind,
) -> Result<Sealed, SealError> {
    seal_how(by, recipients, message, random, kind, true)
}

/// Mail with no zeros: what a sender who turned "Hide message length" off keeps on the chain.
pub fn seal_shown(
    by: &Who,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; 64],
) -> Result<Sealed, SealError> {
    seal_how(by, recipients, message, random, Kind::Mail, false)
}

pub fn seal_how(
    by: &Who,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; 64],
    kind: Kind,
    hidden: bool,
) -> Result<Sealed, SealError> {
    let (mut sealed, what) = seal::seal(&by.pin(), recipients, message, random, kind, hidden)?;
    sealed.sig = by.sign(&what);
    Ok(sealed)
}

/// Signs an envelope again as it is now (after a test changed it).
pub fn resign(sealed: &mut Sealed, by: &Who) {
    sealed.sig = by.sign(&seal::to_sign(sealed, Kind::Mail).unwrap());
}

/// Both steps of opening, with the reader's vault between them: mail.
pub fn open(me: &Who, sealed: &Sealed, sender: &PinnedKey) -> Result<Message, OpenError> {
    open_as(me, sealed, sender, Kind::Mail)
}

pub fn open_as(
    me: &Who,
    sealed: &Sealed,
    sender: &PinnedKey,
    kind: Kind,
) -> Result<Message, OpenError> {
    let slot = seal::check(me.account, sealed, sender, kind)?;
    seal::finish(sealed, &slot, &me.secret(&slot))
}

/// Both steps of the receive rules, with the reader's vault between them.
pub fn receive(me: &Who, sealed: &Sealed, lookup: &impl Lookup) -> Received {
    receive_as(me, sealed, lookup, Kind::Mail)
}

pub fn receive_as(me: &Who, sealed: &Sealed, lookup: &impl Lookup, kind: Kind) -> Received {
    match receive::check(me.account, sealed, lookup, kind) {
        Ok(slot) => receive::finish(me.account, sealed, &slot, &me.secret(&slot), lookup),
        Err(reject) => Received::Rejected(reject),
    }
}

pub fn make_op(group: &Group, by: &Who, at_ms: u64, what: What) -> SignedOp {
    let mut op = group.make_op(by.account, by.version, at_ms, what);
    // (An operation over its bounds cannot be packed: there is nothing to sign.)
    if let Some(what) = group::to_sign(&op) {
        op.sig = by.sign(&what);
    }
    op
}

/// An operation as it is, signed by `by` in the name of `signer` at `version`.
pub fn sign_op(by: &Who, op: Op, signer: Account, version: u32) -> SignedOp {
    let mut signed = SignedOp {
        op,
        by: signer,
        by_version: version,
        sig: [0; 64],
    };
    signed.sig = by.sign(&group::to_sign(&signed).unwrap());
    signed
}

pub fn make_hello(
    by: &Who,
    device: Id,
    nonce: [u8; 32],
    fp_local: [u8; 32],
    fp_remote: [u8; 32],
) -> SignedHello {
    let (mut signed, what) =
        hello::make_hello(by.account, by.version, device, nonce, fp_local, fp_remote);
    signed.sig = by.sign(&what);
    signed
}

pub fn make_proof(
    by: &Who,
    mine: &chat_core::wire::Hello,
    theirs: &chat_core::wire::Hello,
) -> Proof {
    Proof {
        sig: by.sign(&hello::make_proof(mine, theirs)),
    }
}

pub fn make_knock(by: &Who, to: Account, at_ms: u64, nonce: [u8; 16]) -> Knock {
    let (mut knock, what) = clear::make_knock(by.account, by.version, to, at_ms, nonce);
    knock.sig = by.sign(&what);
    knock
}

pub fn make_welcome(by: &Who, knock: &Knock, at_ms: u64) -> Welcome {
    let (mut welcome, what) = clear::make_welcome(by.account, by.version, knock, at_ms);
    welcome.sig = by.sign(&what);
    welcome
}

pub fn make_room_line(
    by: &Who,
    room: &str,
    id: Id,
    at_ms: u64,
    text: &str,
    reply_to: Option<Id>,
) -> Result<RoomLine, clear::ClearError> {
    let (mut line, what) =
        clear::make_room_line(room, id, by.account, by.version, at_ms, text, reply_to)?;
    line.sig = by.sign(&what);
    Ok(line)
}

pub fn rnd(n: u8) -> [u8; 64] {
    let mut r = [n; 64];
    for (i, b) in r.iter_mut().enumerate() {
        *b = b.wrapping_mul(31).wrapping_add(i as u8);
    }
    r
}

pub fn text(conv: Id, id: u8, s: &str) -> Message {
    Message {
        id: [id; 16],
        conv,
        sent_ms: 1_700_000_000_000 + id as u64,
        body: Body::Text(Text {
            text: s.to_string(),
            reply_to: None,
            attachments: vec![],
        }),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A device's view: the keys it pinned, the groups it has, the ids it saw.
#[derive(Default)]
pub struct World {
    pub pins: HashMap<Account, PinnedKey>,
    pub groups: HashMap<Id, Group>,
    pub seen: RefCell<HashSet<(Account, Id)>>,
}

impl World {
    pub fn knowing(people: &[&Who]) -> World {
        let mut w = World::default();
        for p in people {
            w.pins.insert(p.account, p.pin());
        }
        w
    }
    pub fn key_of(&self) -> impl Fn(Account, u32) -> Option<PinnedKey> + '_ {
        |a, v| self.pins.get(&a).filter(|p| p.version == v).copied()
    }
}

impl Lookup for World {
    fn pin(&self, account: Account) -> Option<PinnedKey> {
        self.pins.get(&account).copied()
    }
    fn membership(&self, conv: &Id, account: Account) -> Membership {
        match self.groups.get(conv) {
            Some(g) => Membership::Group(g.is_member(account)),
            None => Membership::Unknown,
        }
    }
    fn seen(&self, from: Account, id: &Id) -> bool {
        self.seen.borrow().contains(&(from, *id))
    }
}

/// A frame of a verified direct channel: an envelope of Chat's schema.
pub use chat_core::schema::ChatWire as Frame;

/// Opens what a verified direct channel carried.
pub fn open_frame(bytes: &[u8]) -> Result<Frame, chat_core::wire::WireError> {
    use chat_core::schema::{open, Carrier, Refused};
    match open(Carrier::Channel, bytes) {
        Ok((frame, _)) => Ok(frame),
        Err(Refused::TooLarge) => Err(chat_core::wire::WireError::TooLarge),
        Err(_) => Err(chat_core::wire::WireError::Malformed),
    }
}
