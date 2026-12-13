//! Sealing a message to accounts and opening one.
//!
//! The content key is random per message. Each slot is that key sealed to
//! one account's key in Chat (`psibase_app_keys::seal_to`: a one-time key
//! of its own, a KEM secret bound to the network, the account, the app and
//! the slot's context, and a box). The whole envelope is signed by the
//! sender's key in Chat.
//!
//! NO PRIVATE KEY IS HERE. [`seal`] answers the envelope and WHAT ITS
//! SENDER'S VAULT IS TO SIGN; the caller puts the signature in `sig`.
//! [`check`] verifies the signature and answers the receiver's slot: the
//! one-time key and context its vault is asked the secret of; [`finish`]
//! opens with that secret. Nothing is asked of a vault for an envelope
//! whose signature does not verify.

use crate::keys::{self, digest, PinnedKey, ToSign};
use crate::pad;
use crate::wire::{
    self, Account, Message, Sealed, SealedHeader, Slot, WireError, MAX_SEALED, MAX_SLOTS, SLOT_BOX,
    SUITE_ROOTS,
};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use psibase_app_keys as app_keys;
use sha2::Sha256;
use zeroize::Zeroizing;

pub const DOMAIN_SEALED: &[u8] = b"psibase chat/2/sealed";
const SALT_RANDOM: &[u8] = b"psibase chat/2/seal-random";

/// Random bytes one `seal` takes.
pub const SEAL_RANDOM: usize = 64;

/// Which sealed type of Chat's schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Mail,
    Intro,
    /// A call's media offer, its answer, and every other signal of a call.
    CallOffer,
    CallAnswer,
    Call,
}

/// WHAT KIND OF ENVELOPE a `Sealed` is: the type of Chat's schema it rides
/// in, and the version of the schema at which that type was defined as
/// this envelope has it (`keys::since_at`). Both are in the context of the
/// signature and of every slot, so mail never opens or verifies as an
/// introduction, and what was sealed under one definition of `mail` never
/// opens under another.
///
/// `Kind::Mail` (and the other four) is the type AS THIS CODE SEALS IT.
/// An envelope that came from a carrier is `Kind::Mail.of(version)`, with
/// the schema version its header names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    what: What,
    since: u32,
}

#[allow(non_upper_case_globals)]
impl Kind {
    pub const Mail: Kind = Kind {
        what: What::Mail,
        since: keys::FRAMED,
    };
    pub const Intro: Kind = Kind {
        what: What::Intro,
        since: keys::FRAMED,
    };
    pub const CallOffer: Kind = Kind {
        what: What::CallOffer,
        since: keys::FRAMED,
    };
    pub const CallAnswer: Kind = Kind {
        what: What::CallAnswer,
        since: keys::FRAMED,
    };
    pub const Call: Kind = Kind {
        what: What::Call,
        since: keys::FRAMED,
    };
}

impl Kind {
    pub fn what(self) -> What {
        self.what
    }

    pub fn name(self) -> &'static str {
        match self.what {
            What::Mail => "mail",
            What::Intro => "intro",
            What::CallOffer => "call-offer",
            What::CallAnswer => "call-answer",
            What::Call => "call",
        }
    }

    /// This type as an envelope whose header names the schema version
    /// `version` has it.
    pub fn of(self, version: u32) -> Kind {
        Kind {
            what: self.what,
            since: keys::since_at(self.name(), version),
        }
    }

    /// The version of the schema that defined it.
    pub fn since(self) -> u32 {
        self.since
    }

    /// What it opens to is a frame around the packed message
    /// (`crate::pad`); before version 4 it was the packed message itself.
    pub fn framed(self) -> bool {
        self.since >= keys::FRAMED
    }

    fn context(self) -> Vec<u8> {
        keys::context_at(self.name(), self.since)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    NoRecipients,
    TooManyRecipients,
    /// An account is listed twice.
    DuplicateRecipient(Account),
    /// The key of an account is not a point of the curve.
    BadKey(Account),
    /// A field of the message is over its bound, or the result is over `MAX_SEALED`.
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The signature does not verify under the pinned key of `from`.
    BadSignature,
    /// The sender's key version is not the pinned one: read its roots again.
    WrongKeyVersion,
    /// No slot for this account.
    NotForMe,
    /// A slot or the content does not open.
    Tampered,
    Malformed,
    TooLarge,
}

/// The context of a slot: the envelope's type, then who sealed it. (Whom
/// it is for is in the secret itself: the vault binds the account.)
pub fn slot_context(kind: Kind, from: Account) -> Vec<u8> {
    let mut context = kind.context();
    context.extend_from_slice(b"/slot/");
    context.extend_from_slice(&from.to_le_bytes());
    context
}

fn header_aad(sealed: &Sealed) -> Result<[u8; 32], WireError> {
    let header = SealedHeader {
        suite: sealed.suite,
        from: sealed.from,
        from_version: sealed.from_version,
        slots: sealed.slots.clone(),
    };
    Ok(digest(b"", &wire::pack(&header)?))
}

/// What the sender signs: SHA-256("psibase chat/2/sealed" | pssz(Sealed
/// with sig zeroed)), as a message of the envelope's type.
pub fn to_sign(sealed: &Sealed, kind: Kind) -> Result<ToSign, WireError> {
    let mut unsigned = sealed.clone();
    unsigned.sig = [0u8; 64];
    Ok(ToSign::at(
        kind.name(),
        kind.since(),
        digest(DOMAIN_SEALED, &wire::pack(&unsigned)?),
    ))
}

/// Seals `message` from `from` (the sender's own pinned key: its account
/// and the version of its roots) to every key of `recipients` (the sender
/// passes its own pinned key among them to give its other devices a slot).
/// THE ENVELOPE IS NOT SIGNED: its `sig` is zero until the caller puts in
/// what the sender's vault signed for the [`ToSign`] answered with it.
///
/// `random` must be fresh for every call. The slots' one-time keys, the
/// content key and the nonce are derived from it and from the message, so
/// that a repeated `random` with another message does not repeat a key.
///
/// WHAT IS SEALED IS A FRAME around the packed message (`crate::pad`).
/// `hidden`: it is padded with zeros to its bucket's length, so that the
/// sealed bytes say no more of the message's length than the bucket. The
/// caller says `false` only for what is kept on the chain by a sender who
/// chose so; what goes device to device is always hidden. ONE EXEMPTION:
/// a message so large that its bucket would not fit an envelope
/// (`MAX_SEALED`; above 248 KiB, far more than the chain's mailbox takes,
/// so it only ever goes device to device) is sealed without zeros rather
/// than refused. `kind` is sealed as this code defines it, whatever
/// version it was read at.
pub fn seal(
    from: &PinnedKey,
    recipients: &[PinnedKey],
    message: &Message,
    random: &[u8; SEAL_RANDOM],
    kind: Kind,
    hidden: bool,
) -> Result<(Sealed, ToSign), SealError> {
    let kind = kind.of(keys::SCHEMA_VERSION);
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
    let packed = Zeroizing::new(wire::pack(message).map_err(|_| SealError::TooLarge)?);
    let hidden = hidden && pad::bucket(4 + packed.len()) <= room(recipients.len());
    let plain = Zeroizing::new(pad::frame(&packed[..], hidden));

    let hk = Hkdf::<Sha256>::new(Some(&digest(SALT_RANDOM, &plain[..])), random);
    let mut content_key = Zeroizing::new([0u8; 32]);
    hk.expand(b"key", &mut *content_key)
        .expect("32 bytes is a valid HKDF length");
    let mut nonce = [0u8; 12];
    hk.expand(b"nonce", &mut nonce)
        .expect("12 bytes is a valid HKDF length");

    let context = slot_context(kind, from.account);
    let mut slots = Vec::with_capacity(recipients.len());
    for (index, r) in recipients.iter().enumerate() {
        // A one-time key of its own for each slot; the counter is raised
        // until the bytes are a scalar (they are, but for 1 in 2^128).
        let mut wrapped = None;
        for counter in 0u8..=255 {
            let mut ephemeral = Zeroizing::new([0u8; 32]);
            hk.expand_multi_info(
                &[b"eph", &(index as u16).to_le_bytes(), &[counter]],
                &mut *ephemeral,
            )
            .expect("32 bytes is a valid HKDF length");
            match app_keys::seal_to(&r.enc, &r.scope(), &context, &content_key[..], &ephemeral) {
                Ok(sealed) => {
                    wrapped = Some(sealed);
                    break;
                }
                // (Not the one-time key's fault unless the account's key is good.)
                Err(app_keys::Error::InvalidKey) if keys::valid_key(&r.enc) => continue,
                Err(_) => return Err(SealError::BadKey(r.account)),
            }
        }
        let wrapped: [u8; SLOT_BOX] = wrapped
            .and_then(|sealed| sealed.try_into().ok())
            .ok_or(SealError::BadKey(r.account))?;
        slots.push(Slot {
            to: r.account,
            version: r.version,
            wrapped,
        });
    }

    let mut sealed = Sealed {
        suite: SUITE_ROOTS,
        from: from.account,
        from_version: from.version,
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
    let what = to_sign(&sealed, kind).map_err(|_| SealError::TooLarge)?;
    Ok((sealed, what))
}

/// The most bytes of a frame that an envelope with this many slots holds
/// (a packed `Sealed` is at most `MAX_SEALED` bytes; the AEAD adds 16).
pub fn room(slots: usize) -> usize {
    // (The fixed part of a `Sealed` and its two offsets: 101 bytes; a slot: 93.)
    MAX_SEALED.saturating_sub(101 + slots * 93 + 16)
}

/// Checks the signature of an envelope under the sender's pinned key,
/// without opening it.
pub fn verify(sealed: &Sealed, sender: &PinnedKey, kind: Kind) -> Result<(), OpenError> {
    if sealed.suite != SUITE_ROOTS {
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
    let what = to_sign(sealed, kind).map_err(|e| match e {
        WireError::TooLarge => OpenError::TooLarge,
        WireError::Malformed => OpenError::Malformed,
    })?;
    if !keys::verify(sender, &what, &sealed.sig) {
        return Err(OpenError::BadSignature);
    }
    Ok(())
}

/// The slot of an envelope that is for this account: what its vault is
/// asked (`eph`, `context`), and the box the answer opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MySlot {
    /// The slot's one-time public key.
    pub eph: [u8; 33],
    pub context: Vec<u8>,
    boxed: Vec<u8>,
    /// What the content opens to is a frame (the envelope's kind says so).
    framed: bool,
}

/// THE FIRST STEP of opening an envelope for account `me`: the signature
/// is checked under `sender` (the pinned keys of `sealed.from`), then this
/// account's slot is found. Nothing is asked of a vault, and nothing is
/// decrypted, for an envelope the signature does not cover.
pub fn check(
    me: Account,
    sealed: &Sealed,
    sender: &PinnedKey,
    kind: Kind,
) -> Result<MySlot, OpenError> {
    verify(sealed, sender, kind)?;
    let slot = sealed
        .slots
        .iter()
        .find(|s| s.to == me)
        .ok_or(OpenError::NotForMe)?;
    // (A one-time key that is no point of the curve: no vault is asked about it.)
    let (eph, boxed) = app_keys::split_sealed(&slot.wrapped).map_err(|_| OpenError::Tampered)?;
    Ok(MySlot {
        eph,
        context: slot_context(kind, sealed.from),
        boxed: boxed.to_vec(),
        framed: kind.framed(),
    })
}

/// THE SECOND STEP: with the secret the account's vault gave for the
/// slot's one-time key and context, the content key is taken out of the
/// slot's box and the content is opened.
pub fn finish(sealed: &Sealed, slot: &MySlot, secret: &[u8; 32]) -> Result<Message, OpenError> {
    let content_key = Zeroizing::new(
        app_keys::box_open(secret, &slot.context, &slot.boxed).map_err(|_| OpenError::Tampered)?,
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
    // (An envelope of before version 4 is the packed message itself: its kind said so, and the kind is what the
    // signature and this slot's secret were checked under.)
    let packed = if slot.framed {
        pad::unframe(&plain[..]).map_err(|_| OpenError::Malformed)?
    } else {
        &plain[..]
    };
    wire::unpack::<Message>(packed).map_err(|e| match e {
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
