//! The sign-in rules of a host's password accounts, in one place: for the
//! node's sign-in service, which checks a password, for the tool and the
//! terminal client, which stretch one, and for the tests of every other
//! client.
//!
//! A HOST ACCOUNT is an account on `auth-any` with a row of host data
//! (`auth-any.setHost`, `auth-any.newAccount`). A node's gateway then takes
//! a request as the account only with the account's own sign-in at that
//! node. This crate says what the row holds for an account with a password
//! and what a node makes of a try at it:
//!
//! ```text
//! HostData       { version: u8 = 1, password: optional<PasswordRecord> }
//!                (pSSZ; its cap is 2,048 bytes, what `auth-any` keeps)
//! PasswordRecord { key: [u8; 8], mac: [u8; 32] }                 (pSSZ)
//! salt      = "psibase password v1" 0x00, the chain's id (32 bytes),
//!             the account (u64, little endian)
//! stretched = scrypt(NFKC(password) as UTF-8, salt,
//!                    N = 2^17, r = 8, p = 1, 32 bytes)
//! recordKey = HKDF-SHA256(secret, no salt, "psibase sign-in record v1")
//! tokenKey  = HKDF-SHA256(secret, no salt, "psibase sign-in token v1")
//! key       = the first 8 bytes of
//!             HMAC-SHA256(recordKey, "psibase sign-in key id v1")
//! mac       = HMAC-SHA256(recordKey, "psibase password record v1" 0x00,
//!                         the account, stretched)
//! ```
//!
//! WHO MAKES WHAT. The person's device makes `stretched` ([`stretch`]) and
//! sends that; the password never leaves the device. `secret` is the
//! provider's secret, 32 random bytes that each node of one provider holds
//! in its vault. A node makes `mac` with it ([`RecordKey::record`]) and
//! compares ([`RecordKey::check`]). The chain holds `key` and `mac` only:
//! a copy of the chain's state, without the secret, is nothing to try
//! passwords against. `key` says under which provider's key a record
//! stands, so a node tells a record of another provider, or of a secret it
//! no longer holds, from a wrong password.
//!
//! WRONG TRIES ([`one_try`]). Three in a row are free. After that the wait
//! before the next try doubles from 1 second to 5 minutes, counted from the
//! last wrong try by the clock the caller hands in. While an account waits
//! nothing is looked at, a right password neither.
//!
//! `vectors/sign-in.json` pins every formula, for this crate and for any
//! other program that stretches a password or reads a record. Nothing here
//! reads a clock, makes a random number or keeps anything.

use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use psio::{PsszPack, PsszUnpack};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// The `version` of the [`HostData`] this crate writes and reads.
pub const VERSION: u8 = 1;
/// What the salt of a password starts with, before a zero byte.
pub const SALT_LABEL: &[u8] = b"psibase password v1";
/// HKDF's `info` for the key records are made with.
pub const RECORD_KEY_INFO: &[u8] = b"psibase sign-in record v1";
/// HKDF's `info` for the key sign-in tokens are signed with.
pub const TOKEN_KEY_INFO: &[u8] = b"psibase sign-in token v1";
/// What is keyed to give a record key's public name.
pub const KEY_ID_LABEL: &[u8] = b"psibase sign-in key id v1";
/// What a record's `mac` starts with, before a zero byte.
pub const RECORD_LABEL: &[u8] = b"psibase password record v1";
/// scrypt's cost: N = 2^17, r = 8, p = 1 (128 MiB), 32 bytes out.
pub const SCRYPT_LOG_N: u8 = 17;
pub const SCRYPT_R: u32 = 8;
pub const SCRYPT_P: u32 = 1;
/// Wrong tries in a row before the next one has to wait.
pub const FREE_TRIES: u32 = 3;
/// The first wait, in seconds; each further wrong try doubles it.
pub const FIRST_WAIT: u64 = 1;
/// The longest wait, in seconds.
pub const LONGEST_WAIT: u64 = 300;

/// A chain's id.
pub type ChainId = [u8; 32];
/// The provider's secret.
pub type Secret = [u8; 32];
/// What a device makes of a password and sends in its place.
pub type Stretched = [u8; 32];

/// Why host data could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The bytes are not the pSSZ of a [`HostData`].
    NotHostData,
    /// A version this crate does not know. Nothing of it is read.
    UnknownVersion(u8),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::NotHostData => f.write_str("not the host data of a password account"),
            Error::UnknownVersion(version) => {
                write!(f, "host data of version {version}, which is not known here")
            }
        }
    }
}

impl std::error::Error for Error {}

/// An account's password as the chain holds it.
///
/// It declares no cap: it is 40 bytes, and it grows only inside the 255
/// bytes its one-byte width holds. Another kind of record (a passkey, say)
/// is a new optional member of [`HostData`], not a new member here.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PasswordRecord {
    /// Under which provider's key the record stands ([`RecordKey::id`]).
    pub key: [u8; 8],
    /// The stretched password and the account, keyed.
    pub mac: [u8; 32],
}

/// The host data of a password account: the bytes of its row at `auth-any`.
///
/// ITS CAP IS THE MOST `auth-any` KEEPS FOR AN ACCOUNT, 2,048 bytes,
/// declared from the start and for good. The format fixes the width of a
/// record's header and offsets from the type's largest size, for the life
/// of the type (here 2 bytes), and host data that a chain holds is read for
/// as long as the chain lives. So further optional members may follow
/// `password` later, as long as the whole stays within the cap: a reader
/// that does not know them passes over them, and a reader that knows them
/// reads what was written before they were there.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
#[pssz(max_dynamic_data = 2048)]
pub struct HostData {
    pub version: u8,
    pub password: Option<PasswordRecord>,
}

impl HostData {
    /// A row and no way in: the account is left to its host, and no
    /// password opens it.
    pub fn with_no_password() -> Self {
        Self {
            version: VERSION,
            password: None,
        }
    }

    pub fn with_password(record: PasswordRecord) -> Self {
        Self {
            version: VERSION,
            password: Some(record),
        }
    }

    /// The bytes `auth-any` keeps.
    pub fn packed(&self) -> Vec<u8> {
        psio::to_pssz(self)
    }

    /// Reads the bytes `auth-any` keeps. Any account may set any bytes as
    /// its own host data, so these are checked as bytes nobody vouched for.
    pub fn unpacked(bytes: &[u8]) -> Result<Self, Error> {
        let data: Self = psio::from_pssz(bytes).map_err(|_| Error::NotHostData)?;
        if data.version != VERSION {
            return Err(Error::UnknownVersion(data.version));
        }
        Ok(data)
    }
}

fn salt(chain: &ChainId, account: u64) -> Vec<u8> {
    let mut salt = SALT_LABEL.to_vec();
    salt.push(0);
    salt.extend_from_slice(chain);
    salt.extend_from_slice(&account.to_le_bytes());
    salt
}

/// What a device sends in place of the password of `account` on `chain`.
///
/// `password` IS THE NFKC FORM ALREADY: the caller normalizes what was
/// typed, and nothing here does.
///
/// For a device, a tool, a test. A node never calls it: it is handed the
/// result. It takes 128 MiB and about a second.
pub fn stretch(password: &str, chain: &ChainId, account: u64) -> Stretched {
    let cost = scrypt::Params::new(SCRYPT_LOG_N, SCRYPT_R, SCRYPT_P, 32)
        .expect("the cost above is one scrypt takes");
    let mut stretched = [0u8; 32];
    scrypt::scrypt(
        password.as_bytes(),
        &salt(chain, account),
        &cost,
        &mut stretched,
    )
    .expect("32 bytes is a length scrypt gives");
    stretched
}

fn hkdf(secret: &Secret, info: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    Hkdf::<Sha256>::new(None, secret)
        .expand(info, &mut key)
        .expect("32 bytes is a length HKDF gives");
    key
}

fn keyed(key: &[u8; 32]) -> HmacSha256 {
    <HmacSha256 as Mac>::new_from_slice(key).expect("HMAC takes a key of any length")
}

/// The key a provider's nodes sign sign-in tokens with and check them by.
pub fn token_key(secret: &Secret) -> [u8; 32] {
    hkdf(secret, TOKEN_KEY_INFO)
}

/// What a try at a password came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    /// The record was made from this stretched password, for this
    /// account, under this key.
    Right,
    /// A record under this key, and not of this password and account.
    Wrong,
    /// A record under another key: another provider's, or a secret this
    /// node no longer holds. No password can be checked against it here.
    /// This is for the node's admin: the person is told what
    /// [`Checked::Wrong`] tells.
    AnotherKey,
    /// Nothing a password opens: host data with no password. A caller
    /// says the same of an account with no host data, of host data that
    /// [`HostData::unpacked`] refuses and of no account at all.
    NoPassword,
}

/// The key a provider's nodes make password records with and check them
/// by. Made from the secret when it is needed; it has no bytes to hand out.
pub struct RecordKey([u8; 32]);

impl RecordKey {
    pub fn of(secret: &Secret) -> Self {
        Self(hkdf(secret, RECORD_KEY_INFO))
    }

    /// The `key` of every record under this key. Not a secret: the chain
    /// holds it.
    pub fn id(&self) -> [u8; 8] {
        let mut mac = keyed(&self.0);
        mac.update(KEY_ID_LABEL);
        let whole = mac.finalize().into_bytes();
        let mut id = [0u8; 8];
        id.copy_from_slice(&whole[..8]);
        id
    }

    fn mac(&self, account: u64, stretched: &Stretched) -> HmacSha256 {
        let mut mac = keyed(&self.0);
        mac.update(RECORD_LABEL);
        mac.update(&[0]);
        mac.update(&account.to_le_bytes());
        mac.update(stretched);
        mac
    }

    /// The record of `account`'s password, to be kept as its host data.
    pub fn record(&self, account: u64, stretched: &Stretched) -> PasswordRecord {
        PasswordRecord {
            key: self.id(),
            mac: self.mac(account, stretched).finalize().into_bytes().into(),
        }
    }

    /// Is `stretched` the password of `account`, whose host data is `data`?
    /// The two macs are compared in constant time.
    pub fn check(&self, account: u64, stretched: &Stretched, data: &HostData) -> Checked {
        let Some(record) = &data.password else {
            return Checked::NoPassword;
        };
        if record.key != self.id() {
            return Checked::AnotherKey;
        }
        match self.mac(account, stretched).verify_slice(&record.mac) {
            Ok(()) => Checked::Right,
            Err(_) => Checked::Wrong,
        }
    }
}

/// An account's wrong tries in a row, as one node counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongTries {
    /// How many, in a row.
    pub wrong: u32,
    /// When the last one was: seconds of the node's clock.
    pub last: u64,
}

/// The seconds to wait after `wrong` wrong tries in a row before the next
/// try is looked at.
pub fn wait_after(wrong: u32) -> u64 {
    if wrong < FREE_TRIES {
        return 0;
    }
    // (2^9 seconds is past the longest wait: no larger shift is made)
    let doubled = FIRST_WAIT << (wrong - FREE_TRIES).min(9);
    doubled.min(LONGEST_WAIT)
}

impl WrongTries {
    /// The seconds the account still waits at `now`; 0 where the next try
    /// is looked at. A clock that went back makes the wait no shorter.
    pub fn still_to_wait(&self, now: u64) -> u64 {
        wait_after(self.wrong).saturating_sub(now.saturating_sub(self.last))
    }
}

/// What a node answers to one try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The password is the account's.
    Right,
    /// Not let in. Why is for the node's admin and for tests: the person
    /// is told one text, whatever it is.
    Refused(Checked),
    /// The account waits: nothing was looked at. The seconds until a try
    /// is looked at again.
    Wait(u64),
}

/// One try at an account's password.
///
/// `tries` is the account's count as the node holds it (`None`: it holds
/// none), `now` the node's clock in seconds. `look` reads the account's
/// host data and checks the password ([`RecordKey::check`]); it is called
/// only where the account does not wait. Returns the answer and the count
/// as the node is to hold it from now on (`None`: none).
///
/// Only a try at a record counts, so a node holds no count for an account
/// that has no password.
pub fn one_try(
    tries: Option<WrongTries>,
    now: u64,
    look: impl FnOnce() -> Checked,
) -> (Answer, Option<WrongTries>) {
    let wait = tries.map_or(0, |tries| tries.still_to_wait(now));
    if wait > 0 {
        return (Answer::Wait(wait), tries);
    }
    match look() {
        Checked::Right => (Answer::Right, None),
        Checked::NoPassword => (Answer::Refused(Checked::NoPassword), None),
        why @ (Checked::Wrong | Checked::AnotherKey) => {
            let wrong = tries.map_or(0, |tries| tries.wrong).saturating_add(1);
            (Answer::Refused(why), Some(WrongTries { wrong, last: now }))
        }
    }
}
