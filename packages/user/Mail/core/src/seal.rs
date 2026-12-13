//! Sealing and opening.
//!
//! One content key per message: `text = AES-256-GCM(key, nonce, plain)`
//! with the SHA-256 of the packed header as AAD, so a slot cannot be moved
//! to another envelope. The key is sealed to each reader's key in this app
//! with a one-time key of its own (a slot). The sender signs the whole.
//!
//! The two private operations are not here. Sealing ends in an
//! [`Unsigned`] whose `digest` the vault signs; opening starts with the
//! reader's slot, whose one-time key the vault turns into a secret.

use crate::keys::{Boxes, PeerKeys};
use crate::sha256;
use crate::wire::{self, Cid, Header, Mail, SealedMail, Slot, SUITE};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

const DOMAIN_SEALED: &[u8] = b"psibase mail/1/sealed";
const DOMAIN_SLOT: &[u8] = b"psibase mail/1/slot";

/// The random bytes one sealing takes: all fresh.
#[derive(Debug, Clone)]
pub struct Random {
    pub content_key: [u8; 32],
    pub nonce: [u8; 12],
    /// The one-time key of each slot is made from this, the slot's place and its reader.
    pub ephemeral: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    NoReader,
    TooManyReaders,
    /// A reader is named twice.
    Twice,
    /// A reader's key refused to seal.
    Key,
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    Suite,
    /// The envelope has no slot for this account.
    NotForYou,
    /// The slot is not a box, or does not open with the secret given.
    Slot,
    /// The content does not open: not what the header was made with.
    Content,
    /// The signature is not the sender's.
    Signature,
    /// It opens to something that is not what it should be.
    Malformed,
    /// The mail inside says another sender than the envelope.
    From,
    /// The mail inside does not name this reader, nor is the envelope a blind copy for it.
    NotAddressed,
}

/// An envelope with no signature yet, and what the sender signs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsigned {
    pub sealed: SealedMail,
    pub digest: [u8; 32],
}

fn header_hash(header: &Header) -> [u8; 32] {
    sha256(&[&psio::to_pssz(header)])
}

/// What the sender signs.
pub fn digest(sealed: &SealedMail) -> [u8; 32] {
    sha256(&[DOMAIN_SEALED, &header_hash(&sealed.header), &sealed.nonce, &sha256(&[&sealed.text])])
}

/// Compresses and seals `plain` (a packed [`Mail`] or [`wire::Intro`]) from `from` to
/// `readers` (each once; the sender's own account is one of them if its
/// other devices are to open it).
pub fn seal(context: &[u8], from: &str, from_version: u32, readers: &[(&str, &dyn PeerKeys)], plain: &[u8], random: &Random, hidden: bool) -> Result<Unsigned, SealError> {
    if readers.is_empty() {
        return Err(SealError::NoReader);
    }
    if readers.len() > wire::MAX_RECIPIENTS + 2 {
        return Err(SealError::TooManyReaders);
    }
    let mut slots = Vec::with_capacity(readers.len());
    for (at, (to, keys)) in readers.iter().enumerate() {
        if readers[..at].iter().any(|(other, _)| other == to) {
            return Err(SealError::Twice);
        }
        let ephemeral = sha256(&[DOMAIN_SLOT, &random.ephemeral, &(at as u32).to_le_bytes(), to.as_bytes()]);
        let boxed = keys.seal(context, &random.content_key, &ephemeral).ok_or(SealError::Key)?;
        slots.push(Slot { to: to.to_string(), version: keys.version(), boxed });
    }
    let header = Header { suite: SUITE, from: from.to_string(), from_version, slots };
    let cipher = Aes256Gcm::new_from_slice(&random.content_key).expect("a 32-byte key");
    // Compressed, framed (`hidden`: padded to a bucket's length), then sealed: always (crate::pack).
    let packed = crate::pack::frame(&crate::pack::squeeze(plain).ok_or(SealError::TooLarge)?, hidden);
    let text = cipher.encrypt(Nonce::from_slice(&random.nonce), Payload { msg: &packed, aad: &header_hash(&header) }).map_err(|_| SealError::TooLarge)?;
    let sealed = SealedMail { header, nonce: random.nonce, text, sig: Vec::new() };
    let digest = digest(&sealed);
    Ok(Unsigned { sealed, digest })
}

impl Unsigned {
    /// With the sender's signature over `digest`.
    pub fn signed(mut self, signature: Vec<u8>) -> SealedMail {
        self.sealed.sig = signature;
        self.sealed
    }
}

/// An envelope's content id: what a pointer names.
pub fn cid(packed: &[u8]) -> Cid {
    sha256(&[packed])
}

/// Whether the signature is that of `sender`'s keys (the caller chose them
/// by the envelope's `from` and `from_version`).
pub fn verify(sealed: &SealedMail, sender: &dyn PeerKeys, context: &[u8]) -> bool {
    sealed.header.suite == SUITE && sender.version() == sealed.header.from_version && sender.verify(context, &digest(sealed), &sealed.sig)
}

/// This reader's slot as (its one-time key, the slot): the first is what the vault is asked about.
pub fn slot_of<'a>(sealed: &'a SealedMail, me: &str, boxes: &dyn Boxes) -> Result<(Vec<u8>, &'a Slot), OpenError> {
    if sealed.header.suite != SUITE {
        return Err(OpenError::Suite);
    }
    let slot = sealed.header.slots.iter().find(|slot| slot.to == me).ok_or(OpenError::NotForYou)?;
    let (eph, _) = boxes.split(&slot.boxed).ok_or(OpenError::Slot)?;
    Ok((eph, slot))
}

/// The plaintext, with the secret the vault gave for this reader's slot.
pub fn open(context: &[u8], sealed: &SealedMail, me: &str, secret: &[u8], boxes: &dyn Boxes) -> Result<Vec<u8>, OpenError> {
    let (_, slot) = slot_of(sealed, me, boxes)?;
    let (_, body) = boxes.split(&slot.boxed).ok_or(OpenError::Slot)?;
    let key = boxes.open(secret, context, &body).ok_or(OpenError::Slot)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| OpenError::Slot)?;
    let packed = cipher.decrypt(Nonce::from_slice(&sealed.nonce), Payload { msg: &sealed.text, aad: &header_hash(&sealed.header) }).map_err(|_| OpenError::Content)?;
    // (Bounded: what a hostile sender compressed costs at most the largest message. crate::pack.)
    let packed = crate::pack::unframe(&packed).map_err(|_| OpenError::Malformed)?;
    crate::pack::unsqueeze(packed, wire::MAX_MAIL).map_err(|_| OpenError::Malformed)
}

/// The mail of an opened envelope, held to the envelope: the same sender,
/// and this reader is named in it or holds a slot of a blind copy (an
/// envelope whose only other slot is the sender's).
pub fn mail_of(sealed: &SealedMail, me: &str, plain: &[u8]) -> Result<Mail, OpenError> {
    let mail: Mail = wire::unpack(plain, wire::MAX_MAIL).map_err(|_| OpenError::Malformed)?;
    if mail.from != sealed.header.from {
        return Err(OpenError::From);
    }
    let named = mail.recipients().any(|to| to == me) || me == mail.from;
    let blind = sealed.header.slots.iter().all(|slot| slot.to == me || slot.to == mail.from);
    if !named && !blind {
        return Err(OpenError::NotAddressed);
    }
    Ok(mail)
}

// ----------------------------------------------- clear, signed, no content

/// What a knock's signature is over.
pub fn knock_digest(knock: &wire::Knock) -> [u8; 32] {
    sha256(&[b"psibase mail/1/knock", knock.from.as_bytes(), &[0], knock.to.as_bytes(), &[0], &knock.from_version.to_le_bytes(), &knock.at_ms.to_le_bytes(), &knock.nonce])
}

pub fn welcome_digest(welcome: &wire::Welcome) -> [u8; 32] {
    sha256(&[b"psibase mail/1/welcome", welcome.from.as_bytes(), &[0], welcome.to.as_bytes(), &[0], &welcome.from_version.to_le_bytes(), &welcome.at_ms.to_le_bytes(), &welcome.nonce])
}

/// A knock is taken for this long around its time.
pub const KNOCK_WINDOW_MS: u64 = 10 * 60 * 1000;

pub fn verify_knock(knock: &wire::Knock, me: &str, sender: &dyn PeerKeys, now_ms: u64) -> bool {
    knock.to == me
        && knock.from != me
        && sender.version() == knock.from_version
        && knock.at_ms.abs_diff(now_ms) <= KNOCK_WINDOW_MS
        && sender.verify(crate::keys::CONTEXT_KNOCK, &knock_digest(knock), &knock.sig)
}

pub fn verify_welcome(welcome: &wire::Welcome, knock: &wire::Knock, sender: &dyn PeerKeys) -> bool {
    welcome.to == knock.from
        && welcome.from == knock.to
        && welcome.nonce == knock.nonce
        && sender.version() == welcome.from_version
        && sender.verify(crate::keys::CONTEXT_WELCOME, &welcome_digest(welcome), &welcome.sig)
}

// ------------------------------------------------------ the direct channel

/// What a hello's signature is over.
pub fn hello_digest(hello: &wire::Hello) -> [u8; 32] {
    sha256(&[b"psibase mail/1/hello", hello.account.as_bytes(), &[0], &hello.version.to_le_bytes(), &hello.device, &hello.nonce, &hello.fp_local, &hello.fp_remote])
}

/// What a proof's signature is over: both hellos' nonces and devices, the prover's first.
pub fn proof_digest(mine: &wire::Hello, theirs: &wire::Hello) -> [u8; 32] {
    sha256(&[b"psibase mail/1/proof", &mine.nonce, &mine.device, &theirs.nonce, &theirs.device])
}

/// Whether the other side's hello is its account's, said in THIS session:
/// its local fingerprint is the one this side sees as remote, and the
/// reverse.
pub fn verify_hello(theirs: &wire::Hello, sender: &dyn PeerKeys, fp_local: &[u8; 32], fp_remote: &[u8; 32]) -> bool {
    theirs.fp_local == *fp_remote
        && theirs.fp_remote == *fp_local
        && sender.version() == theirs.version
        && sender.verify(crate::keys::CONTEXT_HELLO, &hello_digest(theirs), &theirs.sig)
}

pub fn verify_proof(proof: &wire::Proof, theirs: &wire::Hello, mine: &wire::Hello, sender: &dyn PeerKeys) -> bool {
    sender.verify(crate::keys::CONTEXT_PROOF, &proof_digest(theirs, mine), &proof.sig)
}
