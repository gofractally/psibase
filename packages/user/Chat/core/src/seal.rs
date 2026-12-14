//! Sealing a message to accounts and opening one.
//!
//! One ephemeral key per message serves every slot. The content key is
//! random per message; each slot wraps it under
//! HKDF(ECDH(eph, the recipient's enc key)). The whole envelope is signed
//! by the sender.

use crate::keys::{self, digest, Identity, PinnedKey};
use crate::wire::{
    self, Account, Message, Sealed, SealedHeader, Slot, WireError, MAX_SEALED, MAX_SLOTS,
    SUITE_P256,
};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

pub const DOMAIN_SEALED: &[u8] = b"psibase chat/1/sealed";
pub const INFO_SLOT: &[u8] = b"psibase chat/1/slot";
const SALT_RANDOM: &[u8] = b"psibase chat/1/seal-random";

/// Random bytes one `seal` takes.
pub const SEAL_RANDOM: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    NoRecipients,
    TooManyRecipients,
    /// An account is listed twice.
    DuplicateRecipient(Account),
    /// The enc key of an account is not a point of the curve.
    BadKey(Account),
    /// A field of the message is over its bound, or the result is over `MAX_SEALED`.
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The signature does not verify under the pinned sign key of `from`.
    BadSignature,
    /// The sender's key version is not the pinned one: read its chain row again.
    WrongKeyVersion,
    /// No slot for this account.
    NotForMe,
    /// A slot for this account, but for another version of its keys.
    WrongSlotVersion,
    /// A slot or the content does not open.
    Tampered,
    Malformed,
    TooLarge,
}

fn slot_key(shared: &[u8; 32], from: Account, to: Account, eph: &[u8; 33]) -> Zeroizing<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(None, shared);
    let mut key = Zeroizing::new([0u8; 32]);
    hk.expand_multi_info(
        &[INFO_SLOT, &from.to_le_bytes(), &to.to_le_bytes(), eph],
        &mut *key,
    )
    .expect("32 bytes is a valid HKDF length");
    key
}

fn header_aad(sealed: &Sealed) -> Result<[u8; 32], WireError> {
    let header = SealedHeader {
        suite: sealed.suite,
        from: sealed.from,
        from_version: sealed.from_version,
        eph: sealed.eph,
        slots: sealed.slots.clone(),
    };
    Ok(digest(b"", &wire::pack(&header)?))
}

/// What the sender signs: SHA-256("psibase chat/1/sealed" | pssz(Sealed with sig zeroed)).
pub fn signed_digest(sealed: &Sealed) -> Result<[u8; 32], WireError> {
    let mut unsigned = sealed.clone();
    unsigned.sig = [0u8; 64];
    Ok(digest(DOMAIN_SEALED, &wire::pack(&unsigned)?))
}

/// Seals `message` from `from` to every key of `recipients` (the sender
/// passes its own pinned key to give its other devices a slot).
///
/// `random` must be fresh for every call. The ephemeral key, the content
/// key and the nonce are derived from it and from the message, so that a
/// repeated `random` with another message does not repeat a key.
pub fn seal(
    identity: &Identity,
    from: Account,
    from_version: u32,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; SEAL_RANDOM],
) -> Result<Sealed, SealError> {
    if recipients.is_empty() {
        return Err(SealError::NoRecipients);
    }
    if recipients.len() > MAX_SLOTS {
        return Err(SealError::TooManyRecipients);
    }
    for (i, r) in recipients.iter().enumerate() {
        if recipients[..i].iter().any(|p| p.account == r.account) {
            return Err(SealError::DuplicateRecipient(r.account));
        }
    }
    let plain = Zeroizing::new(wire::pack(message).map_err(|_| SealError::TooLarge)?);

    let hk = Hkdf::<Sha256>::new(Some(&digest(SALT_RANDOM, &plain[..])), random);
    let eph_secret = keys::scalar(&hk, b"eph");
    let eph = keys::compress(&eph_secret.public_key());
    let mut content_key = Zeroizing::new([0u8; 32]);
    hk.expand(b"key", &mut *content_key)
        .expect("32 bytes is a valid HKDF length");
    let mut nonce = [0u8; 12];
    hk.expand(b"nonce", &mut nonce)
        .expect("12 bytes is a valid HKDF length");

    let mut slots = Vec::with_capacity(recipients.len());
    for r in recipients {
        let shared = keys::ecdh(&eph_secret, &r.enc).ok_or(SealError::BadKey(r.account))?;
        let key = slot_key(&shared, from, r.account, &eph);
        let cipher = Aes256Gcm::new_from_slice(&*key).expect("32-byte key");
        let wrapped = cipher
            .encrypt(Nonce::from_slice(&[0u8; 12]), &content_key[..])
            .expect("AES-GCM of 32 bytes");
        let mut slot = Slot {
            to: r.account,
            version: r.version,
            wrapped: [0u8; 48],
        };
        slot.wrapped.copy_from_slice(&wrapped);
        slots.push(slot);
    }

    let mut sealed = Sealed {
        suite: SUITE_P256,
        from,
        from_version,
        eph,
        slots,
        nonce,
        text: Vec::new(),
        sig: [0u8; 64],
    };
    let aad = header_aad(&sealed).map_err(|_| SealError::TooLarge)?;
    let cipher = Aes256Gcm::new_from_slice(&*content_key).expect("32-byte key");
    sealed.text = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &plain[..],
                aad: &aad,
            },
        )
        .map_err(|_| SealError::TooLarge)?;
    let digest = signed_digest(&sealed).map_err(|_| SealError::TooLarge)?;
    sealed.sig = identity.sign_digest(&digest);
    Ok(sealed)
}

/// Checks the signature of an envelope under the sender's pinned key,
/// without opening it.
pub fn verify(sealed: &Sealed, sender: &PinnedKey) -> Result<(), OpenError> {
    if sealed.suite != SUITE_P256 {
        return Err(OpenError::Malformed);
    }
    if sealed.slots.len() > MAX_SLOTS || sealed.text.len() > MAX_SEALED {
        return Err(OpenError::TooLarge);
    }
    if sealed.slots.is_empty() || sealed.text.len() < 16 {
        return Err(OpenError::Malformed);
    }
    if sender.account != sealed.from {
        return Err(OpenError::BadSignature);
    }
    if sender.version != sealed.from_version {
        return Err(OpenError::WrongKeyVersion);
    }
    let digest = signed_digest(sealed).map_err(|e| match e {
        WireError::TooLarge => OpenError::TooLarge,
        WireError::Malformed => OpenError::Malformed,
    })?;
    if !keys::verify_digest(&sender.sign, &digest, &sealed.sig) {
        return Err(OpenError::BadSignature);
    }
    Ok(())
}

/// Opens an envelope for account `me` whose key row is at `my_version`.
/// The signature is checked first, under `sender` (the pinned keys of
/// `sealed.from`); nothing is decrypted for an envelope it does not cover.
pub fn open(
    identity: &Identity,
    me: Account,
    my_version: u32,
    sealed: &Sealed,
    sender: &PinnedKey,
) -> Result<Message, OpenError> {
    verify(sealed, sender)?;
    let slot = match sealed
        .slots
        .iter()
        .find(|s| s.to == me && s.version == my_version)
    {
        Some(slot) => slot,
        None if sealed.slots.iter().any(|s| s.to == me) => return Err(OpenError::WrongSlotVersion),
        None => return Err(OpenError::NotForMe),
    };
    let shared = identity.ecdh(&sealed.eph).ok_or(OpenError::Malformed)?;
    let key = slot_key(&shared, sealed.from, me, &sealed.eph);
    let cipher = Aes256Gcm::new_from_slice(&*key).expect("32-byte key");
    let content_key = Zeroizing::new(
        cipher
            .decrypt(Nonce::from_slice(&[0u8; 12]), &slot.wrapped[..])
            .map_err(|_| OpenError::Tampered)?,
    );
    let aad = header_aad(sealed).map_err(|_| OpenError::Malformed)?;
    let cipher = Aes256Gcm::new_from_slice(&content_key[..]).map_err(|_| OpenError::Tampered)?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&sealed.nonce),
                Payload {
                    msg: &sealed.text,
                    aad: &aad,
                },
            )
            .map_err(|_| OpenError::Tampered)?,
    );
    wire::unpack::<Message>(&plain[..]).map_err(|e| match e {
        WireError::TooLarge => OpenError::TooLarge,
        WireError::Malformed => OpenError::Malformed,
    })
}

/// Unpacks an envelope from a carrier: `TooLarge` over `max` bytes (the
/// carrier's limit, at most `MAX_SEALED`).
pub fn unpack(bytes: &[u8], max: usize) -> Result<Sealed, OpenError> {
    if bytes.len() > max.min(MAX_SEALED) {
        return Err(OpenError::TooLarge);
    }
    wire::unpack::<Sealed>(bytes).map_err(|e| match e {
        WireError::TooLarge => OpenError::TooLarge,
        WireError::Malformed => OpenError::Malformed,
    })
}
