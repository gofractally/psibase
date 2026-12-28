//! The lock of the terminal's vault (`APP-KEYS-DESIGN.md`, section 3A).
//!
//! The vault process starts LOCKED and answers nothing of a key until
//! the person's vault password is given. This module is the part of that
//! which is about the password: the file `<home>/vault.lock` (what is
//! not secret: the salt, the cost, the idle time and the lock's PUBLIC
//! key) and the seal of what the process holds while locked.
//!
//! THE SEAL IS ALL HERE, so that it is one change to take it out: the
//! lock's private key is `DeriveKeyPair` (RFC 9180, 7.1.3) of
//! `scrypt(password, salt)`; an account's key roots are held by a locked
//! process only as a box sealed to the lock's public key (HPKE, the suite
//! of the sign-in), which the password opens and nothing else does. The
//! vault process (`vaultd.rs`) knows only [`LockFile::seal`],
//! [`LockFile::opens`] and [`open`].
//!
//! What the file gives whoever reads it: a way to try passwords offline
//! (the salt and the public key say whether a guess is right). scrypt's
//! cost and the password's own strength are the bar. A guessed password
//! opens nothing that is on disk: it is of use only against the running
//! process, whose memory holds the boxes.

use crate::config::{write_private, Home};
use crate::handoff::{self, Wiped};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

/// The least a vault password may be, in characters.
pub const MIN_PASSWORD: usize = 8;
/// The idle time a new lock has, in seconds; and its bounds.
pub const IDLE: u64 = 900;
pub const IDLE_BOUNDS: (u64, u64) = (30, 24 * 3600);
/// scrypt's cost for a lock psicl makes: N = 2^17, r = 8, p = 1 (128 MiB).
pub const COST: Cost = Cost {
    log_n: 17,
    r: 8,
    p: 1,
};
/// The least cost of a lock psicl USES: a file with less is not a lock of
/// psicl's making.
const LEAST_LOG_N: u8 = if cfg!(test) { 4 } else { 15 };
// The label is bytes of the seal, not the program's name, so it stays
// when the program is called something else; no key changes with a name.
const INFO: &[u8] = b"psibase clpsi vault lock v1";

/// What psicl says of a locked vault, wherever it says it: one sentence.
pub const LOCKED: &str =
    "the vault is locked: unlock it with its password (`psicl vault unlock`, in a terminal)";
/// And of a vault that has no password yet.
pub const NO_PASSWORD: &str =
    "the vault has no password yet: `psicl vault unlock`, in a terminal, sets one";
/// What a person is told when the vault is unlocked: what unlocked means.
pub const WHILE_UNLOCKED: &str =
    "While unlocked, other programs you run can ask this vault to open sealed data.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    pub log_n: u8,
    pub r: u32,
    pub p: u32,
}

/// `<home>/vault.lock`: nothing in it is secret.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LockFile {
    v: u32,
    /// `scrypt`.
    kdf: String,
    log_n: u8,
    r: u32,
    p: u32,
    /// 16 bytes, hex.
    salt: String,
    /// The lock's public key: the uncompressed point, 65 bytes, hex.
    public: String,
    /// After this many seconds with nothing asked of it, the vault locks.
    pub idle: u64,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("not hex");
    }
    Ok((0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect())
}

fn path(home: &Home) -> std::path::PathBuf {
    home.path("vault.lock")
}

impl LockFile {
    /// The home's lock: none where there is no file. A file that is not a
    /// lock of psicl's making is an error, never "no password".
    pub fn read(home: &Home) -> Result<Option<LockFile>> {
        let bytes = match std::fs::read(path(home)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", path(home).display()))
            }
        };
        let unusable = || {
            anyhow!(
                "{} is not a lock psicl made: `psicl vault reset` drops it (the keys' files stay)",
                path(home).display()
            )
        };
        let file: LockFile = serde_json::from_slice(&bytes).map_err(|_| unusable())?;
        let sound = file.v == 1
            && file.kdf == "scrypt"
            && file.log_n >= LEAST_LOG_N
            && file.log_n <= 22
            && (1..=16).contains(&file.r)
            && (1..=4).contains(&file.p)
            && unhex(&file.salt).is_ok_and(|salt| salt.len() == 16)
            && unhex(&file.public).is_ok_and(|public| {
                p256::PublicKey::from_sec1_bytes(&public).is_ok() && public.len() == 65
            })
            && (IDLE_BOUNDS.0..=IDLE_BOUNDS.1).contains(&file.idle);
        if !sound {
            return Err(unusable());
        }
        Ok(Some(file))
    }

    pub fn write(&self, home: &Home) -> Result<()> {
        write_private(&path(home), &serde_json::to_vec_pretty(self)?)
    }

    /// A lock for a password, with a salt of its own.
    pub fn make(password: &str, idle: u64, cost: Cost) -> Result<LockFile> {
        if password.chars().count() < MIN_PASSWORD {
            bail!("a vault password is at least {MIN_PASSWORD} characters: nothing was changed");
        }
        let mut file = LockFile {
            v: 1,
            kdf: "scrypt".into(),
            log_n: cost.log_n,
            r: cost.r,
            p: cost.p,
            salt: hex(&handoff::random(16)?),
            public: String::new(),
            idle,
        };
        file.public = hex(&handoff::point(&file.secret(password)?.public_key()));
        Ok(file)
    }

    /// The lock's private key for a password: right or not is the caller's
    /// to compare ([`LockFile::opens`]).
    fn secret(&self, password: &str) -> Result<p256::SecretKey> {
        let params = scrypt::Params::new(self.log_n, self.r, self.p, 32)
            .map_err(|_| anyhow!("the lock's cost is not one scrypt takes"))?;
        let mut seed = [0u8; 32];
        scrypt::scrypt(password.as_bytes(), &unhex(&self.salt)?, &params, &mut seed)
            .map_err(|_| anyhow!("deriving the lock's key"))?;
        let secret = handoff::derive_key_pair(&seed);
        seed.fill(0);
        secret
    }

    /// The lock's private key, where the password is the lock's; nothing
    /// where it is not.
    pub fn opens(&self, password: &str) -> Option<p256::SecretKey> {
        let secret = self.secret(password).ok()?;
        (hex(&handoff::point(&secret.public_key())) == self.public).then_some(secret)
    }

    fn info(account: &str) -> Vec<u8> {
        [INFO, &[account.len() as u8], account.as_bytes()].concat()
    }

    /// What a locked process may hold of an account: `plain` sealed to the
    /// lock's public key, for that account's name.
    pub fn seal(&self, account: &str, plain: &str) -> Result<Vec<u8>> {
        let public = p256::PublicKey::from_sec1_bytes(&unhex(&self.public)?)
            .map_err(|_| anyhow!("the lock's public key"))?;
        let ephemeral = handoff::derive_key_pair(&handoff::random(32)?)?;
        handoff::seal(&public, &Self::info(account), plain.as_bytes(), &ephemeral)
    }
}

/// Opens what [`LockFile::seal`] made for `account`.
pub fn open(secret: &p256::SecretKey, account: &str, sealed: &[u8]) -> Result<Wiped> {
    let mut plain = handoff::open(secret, &LockFile::info(account), sealed)
        .map_err(|_| anyhow!("a sealed box of the vault did not open"))?;
    let text = String::from_utf8(plain.clone())
        .map_err(|_| anyhow!("a sealed box of the vault held no text"));
    plain.fill(0);
    Ok(Wiped::of(text?))
}

/// How long the next try at the password must wait after `wrong` wrong
/// tries in a row: nothing for the first three, then 1 s, doubling, to
/// 64 s.
pub fn wait_after(wrong: u32) -> u64 {
    match wrong {
        0..=2 => 0,
        wrong => 1u64 << (wrong - 3).min(6),
    }
}

#[cfg(test)]
pub(crate) const TEST_COST: Cost = Cost {
    log_n: 4,
    r: 8,
    p: 1,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> Home {
        let dir = std::env::temp_dir().join(format!(
            "psicl-lock-{}-{}",
            std::process::id(),
            hex(&handoff::random(4).unwrap())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    /// Faults caught: `opens` answering a key whatever the password (the
    /// comparison with the lock's public key left out); a box that opens
    /// under another account's name (the name left out of the seal); a
    /// box that holds its text in the clear.
    #[test]
    fn only_the_locks_password_opens_a_box_and_only_under_its_accounts_name() {
        let lock = LockFile::make("correct horse", IDLE, TEST_COST).unwrap();
        let sealed = lock.seal("alice", "the roots of alice").unwrap();
        assert!(
            !sealed.windows(5).any(|w| w == b"roots"),
            "the box holds its text in the clear"
        );
        assert!(lock.opens("correct horsf").is_none());
        assert!(lock.opens("").is_none());
        let secret = lock.opens("correct horse").unwrap();
        assert_eq!(
            open(&secret, "alice", &sealed).unwrap().as_str(),
            "the roots of alice"
        );
        assert!(open(&secret, "bob", &sealed).is_err());
        // Another lock of the same password (another salt) is another key.
        let other = LockFile::make("correct horse", IDLE, TEST_COST).unwrap();
        assert!(open(&other.opens("correct horse").unwrap(), "alice", &sealed).is_err());
    }

    /// Faults caught: a short password taken; a file of lower cost than
    /// psicl writes, or of another form, read as a lock (or as "no
    /// password", which would let the next caller set one).
    #[test]
    fn a_lock_is_made_for_a_password_long_enough_and_a_file_that_is_not_a_lock_is_an_error() {
        assert!(LockFile::make("1234567", IDLE, TEST_COST)
            .unwrap_err()
            .to_string()
            .contains("at least 8"));
        let home = home();
        assert!(LockFile::read(&home).unwrap().is_none());
        let lock = LockFile::make("12345678", 60, TEST_COST).unwrap();
        lock.write(&home).unwrap();
        assert_eq!(LockFile::read(&home).unwrap(), Some(lock.clone()));
        let text = std::fs::read_to_string(path(&home)).unwrap();
        for changed in [
            text.replace("\"logN\": 4", "\"logN\": 3"),
            text.replace("scrypt", "none"),
            text.replace("\"idle\": 60", "\"idle\": 0"),
            "{}".to_string(),
            String::new(),
        ] {
            assert_ne!(changed, text);
            std::fs::write(path(&home), &changed).unwrap();
            assert!(
                LockFile::read(&home)
                    .unwrap_err()
                    .to_string()
                    .contains("not a lock psicl made"),
                "{changed}"
            );
        }
        // (The test's own directory, file by file.)
        let _ = std::fs::remove_file(path(&home));
        let _ = std::fs::remove_dir(&home.0);
    }

    /// Fault caught: a delay that does not grow, or grows without end.
    #[test]
    fn the_wait_after_wrong_tries_is_none_for_three_then_doubles_to_64_seconds() {
        assert_eq!(
            (0..12).map(wait_after).collect::<Vec<_>>(),
            [0, 0, 0, 1, 2, 4, 8, 16, 32, 64, 64, 64]
        );
    }
}
