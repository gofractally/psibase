//! The node's vault: `psinode/VAULT.md`.
//!
//! One master key `M`, sealed to each admin passkey's key, and under it the
//! keys and secrets of the node and of its node-local services, each named
//! `<owner>.<name>`. Nothing of it is on disk in the clear: the file
//! (`<db>/vault`) holds `M` sealed per admin, the epochs of the keys the
//! vault makes (their private halves are derived from `M`), secrets sealed
//! under `M`, and keys that were taken in as the vault module's key files
//! (`psibase_vault`, the same module as in a browser), their passphrase a
//! value made from `M`.
//!
//! Who may ask what is not decided here: the node puts a service's account
//! in front of the names it gives, and gives the admin methods to x-admin
//! alone. What IS decided here: every method that widens who holds `M` or
//! moves key material needs a [`Touch`], the acting admin's unlock secret
//! sealed to a key the node just made, which nothing but that admin's
//! passkey can produce. The service that verified the passkey's assertion
//! is the second wall, not the only one.
//!
//! Every derivation is fixed by the vectors in the tests, for the C++ node.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use p256::ecdsa::signature::hazmat::PrehashSigner;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use p256::{PublicKey, SecretKey};
use psibase_vault::{method, Reply, Request};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type HmacSha256 = Hmac<Sha256>;

/// What a refusal says. For an admin's or an operator's eyes; never a
/// secret, and one text for every way an unlock secret can be wrong.
pub type Result<T> = std::result::Result<T, String>;

/// The page's side: `U = HKDF-SHA256(prf, info = UNLOCK_INFO)`, `prf` the
/// passkey's PRF output for the salt [`PRF_SALT`]. Not computed here.
pub const PRF_SALT: &str = "psibase node vault v1";
pub const UNLOCK_INFO: &str = "psibase node vault unlock v1";

/// The page's unlock secret from the passkey's PRF output: the vault never
/// sees `prf`; this is here so that both sides are held to one vector.
pub fn unlock_secret(prf: &[u8]) -> [u8; 32] {
    hkdf32(prf, &[], UNLOCK_INFO.as_bytes())
}

const ADMIN_INFO: &str = "psibase node vault admin v1";
const UNLOCK_BOX: &str = "psibase node vault unlock box v1";
const MASTER_BOX: &str = "psibase node vault master v1";
const EXPORT_BOX: &str = "psibase node vault export v1";
const CHECK_INFO: &[u8] = b"psibase node vault check v1";
const KEY_INFO: &str = "psibase node vault key v1";
const MAC_INFO: &str = "psibase node vault mac v1";
const SECRET_INFO: &str = "psibase node vault secret v1";
const IMPORT_INFO: &str = "psibase node vault import v1";

/// What the vault of a test node (`psinode --insecure-test-mode`) is made
/// and unlocked from. Every build has it: it keeps nothing secret.
pub const INSECURE_TEST_SECRET: [u8; 32] = *b"psinode insecure test mode v1.\0\0";
const WRONG: &str = "this passkey cannot unlock the node's vault";
const REMOVED: &str = "this passkey was removed from the node's vault";
const LOCKED: &str = "the node's vault is locked";

/// A challenge is good for this long, once.
const CHALLENGE_LIFE: Duration = Duration::from_secs(300);
const MAX_CHALLENGES: usize = 16;
/// A grant ([`NodeVault::grant_signature`]) is good for this long, once.
const GRANT_LIFE: Duration = Duration::from_secs(600);
const MAX_GRANTS: usize = 8;
/// Wrong secrets before the vault makes the next one wait.
const FREE_TRIES: u32 = 3;

/// HKDF-SHA256 (RFC 5869).
pub fn hkdf(ikm: &[u8], salt: &[u8], info: &[u8], out: &mut [u8]) {
    assert!(out.len() <= 255 * 32);
    let mut extract = <HmacSha256 as Mac>::new_from_slice(salt).expect("any key length");
    extract.update(ikm);
    let prk = extract.finalize().into_bytes();
    let mut block: Vec<u8> = Vec::new();
    for (index, chunk) in out.chunks_mut(32).enumerate() {
        let mut expand = <HmacSha256 as Mac>::new_from_slice(&prk).expect("any key length");
        expand.update(&block);
        expand.update(info);
        expand.update(&[index as u8 + 1]);
        block = expand.finalize().into_bytes().to_vec();
        chunk.copy_from_slice(&block[..chunk.len()]);
    }
}

fn hkdf32(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf(ikm, salt, info, &mut out);
    out
}

/// A P-256 private key from `ikm`: HKDF with `info` and one more byte, a
/// counter from 0, until the 32 bytes are a scalar of the curve (the first
/// are, but for one input in 2^32).
pub fn derive_key(ikm: &[u8], info: &str) -> SecretKey {
    for counter in 0u8..=255 {
        let mut full = info.as_bytes().to_vec();
        full.push(counter);
        if let Ok(key) = SecretKey::from_slice(&hkdf32(ikm, &[], &full)) {
            return key;
        }
    }
    unreachable!("256 values in a row that are no scalar")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    let damaged = || "the vault's file is damaged".to_string();
    if text.len() % 2 != 0 || !text.is_ascii() {
        return Err(damaged());
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| damaged()))
        .collect()
}

fn point(key: &PublicKey) -> Vec<u8> {
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    key.to_encoded_point(false).as_bytes().to_vec()
}

fn box_key(
    secret: &SecretKey,
    other: &PublicKey,
    context: &[u8],
    purpose: &str,
    sender: &[u8],
    recipient: &[u8],
) -> Aes256Gcm {
    let shared = p256::ecdh::diffie_hellman(secret.to_nonzero_scalar(), other.as_affine());
    let mut info = purpose.as_bytes().to_vec();
    info.extend_from_slice(sender);
    info.extend_from_slice(recipient);
    let key = hkdf32(shared.raw_secret_bytes(), context, &info);
    Aes256Gcm::new_from_slice(&key).expect("32 bytes")
}

/// `plaintext` for the holder of `recipient`'s private key only: a fresh
/// P-256 key's public point (65 bytes), a nonce (12), and AES-256-GCM of
/// the plaintext under HKDF-SHA256(ECDH x, salt = `context`, info =
/// `purpose` ‖ sender's point ‖ recipient's point), with `context` as the
/// associated data.
pub fn seal_box(recipient: &PublicKey, context: &[u8], purpose: &str, plaintext: &[u8]) -> Vec<u8> {
    let sender = SecretKey::random(&mut OsRng);
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    seal_box_with(&sender, &nonce, recipient, context, purpose, plaintext)
}

fn seal_box_with(
    sender: &SecretKey,
    nonce: &[u8; 12],
    recipient: &PublicKey,
    context: &[u8],
    purpose: &str,
    plaintext: &[u8],
) -> Vec<u8> {
    let (from, to) = (point(&sender.public_key()), point(recipient));
    let cipher = box_key(sender, recipient, context, purpose, &from, &to);
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plaintext,
                aad: context,
            },
        )
        .expect("AES-GCM of a short message");
    let mut out = from;
    out.extend_from_slice(nonce);
    out.extend_from_slice(&sealed);
    out
}

/// What [`seal_box`] sealed, or nothing.
pub fn open_box(
    recipient: &SecretKey,
    context: &[u8],
    purpose: &str,
    boxed: &[u8],
) -> Option<Vec<u8>> {
    if boxed.len() < 65 + 12 + 16 {
        return None;
    }
    let sender = PublicKey::from_sec1_bytes(&boxed[..65]).ok()?;
    let to = point(&recipient.public_key());
    let cipher = box_key(recipient, &sender, context, purpose, &boxed[..65], &to);
    cipher
        .decrypt(
            Nonce::from_slice(&boxed[65..77]),
            Payload {
                msg: &boxed[77..],
                aad: context,
            },
        )
        .ok()
}

/// A name in the vault: `<owner>.<name>`, lower-case letters, digits, `-`
/// and `.`, at most 64 characters.
pub fn valid_label(label: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'.')
    };
    label.len() <= 64
        && matches!(label.split_once('.'), Some((owner, name)) if ok(owner) && !owner.contains('.') && ok(name))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Admin {
    /// The passkey's credential id.
    credential: String,
    /// The name it was enrolled with.
    name: String,
    /// The point of the key made from its unlock secret.
    public: String,
    /// `M` sealed to that key. None: waiting for an admin's approval.
    sealed: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct KeyEntry {
    curve: String,
    /// The epoch that signs.
    epoch: u32,
    /// The next epoch's public key may be read (it is being published).
    prepared: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct SealedSecret {
    nonce: String,
    ciphertext: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
struct File {
    version: u32,
    /// HMAC-SHA256(M, "psibase node vault check v1"): a sealed copy that
    /// opens to something else is refused.
    check: String,
    admins: Vec<Admin>,
    keys: BTreeMap<String, KeyEntry>,
    secrets: BTreeMap<String, SealedSecret>,
    /// Keys that were taken in: the vault module's key file of each.
    imported: BTreeMap<String, String>,
    /// Passkeys an admin removed: the credential's id of each. Such a
    /// passkey's sign-in is refused, and leaves no request to approve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removed: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Never made.
    None,
    Locked,
    Unlocked,
}

/// What a sign-in with an unlock secret did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlock {
    /// The node had no vault: it has one now, and this passkey unlocks it.
    Made,
    Unlocked,
    /// The passkey is recorded and unlocks nothing until an admin whose
    /// passkey does approves it.
    Waiting,
}

/// A fresh key of the node's for one sealed secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Challenge {
    /// The point to seal to (65 bytes).
    pub public: Vec<u8>,
    /// Names the challenge; the box's context.
    pub nonce: [u8; 32],
}

/// An admin's unlock secret, sealed to a [`Challenge`]: proof that this
/// passkey was touched for it.
#[derive(Clone, Debug)]
pub struct Touch<'a> {
    pub credential: &'a [u8],
    pub nonce: &'a [u8],
    /// [`seal_box`] of the 32 bytes to the challenge's point, with the
    /// nonce as context and purpose "psibase node vault unlock box v1".
    pub sealed: &'a [u8],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AdminView {
    pub credential: String,
    pub name: String,
    pub sealed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeyView {
    pub label: String,
    pub curve: String,
    pub epoch: u32,
    pub prepared: bool,
    pub imported: bool,
    /// The public key that signs now, DER, hex.
    pub public: String,
}

/// What the admin page is shown. No private half and no secret's value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct View {
    pub state: &'static str,
    /// The vault was unlocked by `--insecure-test-mode` in this run of
    /// the node, not by a passkey: the admin page says so.
    pub development: bool,
    pub admins: Vec<AdminView>,
    /// While unlocked.
    pub keys: Vec<KeyView>,
    pub secrets: Vec<String>,
}

/// The two kinds of challenge. One is not taken for the other.
#[derive(Clone, Copy)]
enum Pool {
    SignIn = 0,
    Touch = 1,
}

struct Outstanding {
    nonce: [u8; 32],
    key: SecretKey,
    made: Instant,
}

/// An admin's touch, spent on one signing to come: of one digest, by the
/// keys of the accounts named, for one purpose, bound to one value the
/// asker chose. See [`NodeVault::grant_signature`].
struct Grant {
    /// The labels as they were given: separated by commas, in order.
    label: String,
    purpose: String,
    binding: [u8; 32],
    made: Instant,
}

pub struct NodeVault {
    path: PathBuf,
    file: Option<File>,
    master: Option<[u8; 32]>,
    /// The keys that were taken in, unlocked.
    module: psibase_vault::Vault,
    /// What is outstanding, of each kind ([`Pool`]): a sign-in's challenge
    /// is asked for by anybody, and must not push out the challenge of an
    /// admin's touch.
    challenges: [Vec<Outstanding>; 2],
    /// In memory only: a restart or a lock leaves none.
    grants: Vec<Grant>,
    failures: u32,
    not_before: Option<Instant>,
    /// Unlocked without a passkey since this process started.
    development: bool,
    /// The file is there and cannot be used (damaged, of another version,
    /// unreadable): why. Nothing is asked of such a vault and nothing is
    /// written, so that the file is there for whoever repairs it.
    damaged: Option<String>,
    gate: std::sync::Arc<Gate>,
}

/// "Any node that needs a key should not do anything until it has that
/// key" (`psinode/VAULT.md`, section 8), as the node's threads read it
/// without the vault's lock: closed while the node enforces the rule and
/// the vault is not unlocked. A program that links the vault and does not
/// enforce (the tester, a test of one crate) is never closed.
///
/// WHOEVER ACTS ON THE GATE IS TOLD WHEN IT CHANGES ([`Gate::on_change`]):
/// the node's loop reads the gate between two events, and on a node that
/// is idle the next event can be seconds away. The unlock itself is its
/// event.
#[derive(Default)]
pub struct Gate {
    enforced: std::sync::atomic::AtomicBool,
    unlocked: std::sync::atomic::AtomicBool,
    told: std::sync::Mutex<Option<Told>>,
}

/// What a change of the gate calls ([`Gate::on_change`]).
type Told = Box<dyn Fn() + Send + Sync>;

impl Gate {
    /// What the node answers on every host but x-admin's while closed.
    pub const CLOSED: &str =
        "The node has no key yet: an admin signs in at x-admin to unlock the node's vault";

    /// The node does nothing but x-admin's host until the vault is
    /// unlocked, from now on.
    pub fn enforce(&self) {
        self.enforced
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn closed(&self) -> bool {
        use std::sync::atomic::Ordering::Acquire;
        self.enforced.load(Acquire) && !self.unlocked.load(Acquire)
    }

    /// `tell` is called each time the vault is unlocked or locked from
    /// now on, and not when a sign-in or a lock leaves it as it was. It
    /// is called on the thread that unlocked or locked, which holds the
    /// vault: it must not wait, and must not ask the vault anything. One
    /// is kept, the last that was given. The node's loop gives one that
    /// wakes it (psinode, `run.rs`), so that the node takes or leaves its
    /// producer's name at the unlock or the lock, and not at the loop's
    /// next turn for something else (gofractally/psibase#3474).
    pub fn on_change(&self, tell: impl Fn() + Send + Sync + 'static) {
        *self.told.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(tell));
    }

    /// The vault is unlocked, or is not, from now on: whoever asked is
    /// told if that is a change.
    fn set_unlocked(&self, unlocked: bool) {
        let was = self
            .unlocked
            .swap(unlocked, std::sync::atomic::Ordering::AcqRel);
        if was != unlocked {
            if let Some(tell) = &*self.told.lock().unwrap_or_else(|e| e.into_inner()) {
                tell();
            }
        }
    }
}

impl Drop for NodeVault {
    fn drop(&mut self) {
        self.lock();
    }
}

impl NodeVault {
    /// The vault of the database directory `db`: its file is `db/vault`.
    pub fn open(db: &Path) -> Result<NodeVault> {
        let path = db.join("vault");
        let file = match std::fs::read(&path) {
            Ok(bytes) => {
                let file: File = serde_json::from_slice(&bytes)
                    .map_err(|_| "the vault's file is damaged".to_string())?;
                if file.version != 1 {
                    return Err(format!(
                        "the vault's file is of version {}, not 1",
                        file.version
                    ));
                }
                Some(file)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Ok(NodeVault {
            path,
            file,
            master: None,
            module: psibase_vault::Vault::new(),
            challenges: Default::default(),
            grants: Vec::new(),
            failures: 0,
            not_before: None,
            development: false,
            damaged: None,
            gate: Default::default(),
        })
    }

    /// The vault of `db`, or, if its file cannot be used, a vault that
    /// answers everything with the reason and writes nothing. The reason
    /// is returned too, for the node's log.
    pub fn open_or_damaged(db: &Path) -> (NodeVault, Option<String>) {
        match NodeVault::open(db) {
            Ok(vault) => (vault, None),
            Err(reason) => {
                let vault = NodeVault {
                    path: db.join("vault"),
                    file: None,
                    master: None,
                    module: psibase_vault::Vault::new(),
                    challenges: Default::default(),
                    grants: Vec::new(),
                    failures: 0,
                    not_before: None,
                    development: false,
                    damaged: Some(reason.clone()),
                    gate: Default::default(),
                };
                (vault, Some(reason))
            }
        }
    }

    /// Why the vault's file cannot be used, if it cannot.
    /// See [`Gate`].
    pub fn gate(&self) -> std::sync::Arc<Gate> {
        self.gate.clone()
    }

    fn set_master(&mut self, master: Option<[u8; 32]>) {
        let unlocked = master.is_some();
        self.master = master;
        // (After the key is in its place: whoever is told may be on
        // another thread and reads the gate at once.)
        self.gate.set_unlocked(unlocked);
    }

    pub fn damaged(&self) -> Option<&str> {
        self.damaged.as_deref()
    }

    pub fn state(&self) -> State {
        match (&self.file, &self.master) {
            (None, _) => State::None,
            (Some(_), None) => State::Locked,
            (Some(_), Some(_)) => State::Unlocked,
        }
    }

    fn save(&self) -> Result<()> {
        let file = self.file.as_ref().expect("a vault");
        let text = serde_json::to_vec_pretty(file).expect("plain data");
        let tmp = self.path.with_extension("new");
        let write = || -> std::io::Result<()> {
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?;
            f.write_all(&text)?;
            f.sync_all()?;
            std::fs::rename(&tmp, &self.path)?;
            // The rename itself must outlast a power cut: the reply that
            // says the vault was made is followed by a chain booted with
            // its key.
            match self.path.parent() {
                Some(directory) => std::fs::File::open(directory)?.sync_all(),
                None => Ok(()),
            }
        };
        write().map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// A fresh key for one sealed unlock secret, for a sign-in.
    pub fn challenge(&mut self) -> Challenge {
        self.challenge_of(Pool::SignIn)
    }

    /// The same for an admin's touch (approve, remove, export, ...).
    pub fn touch_challenge(&mut self) -> Challenge {
        self.challenge_of(Pool::Touch)
    }

    fn challenge_of(&mut self, pool: Pool) -> Challenge {
        let now = Instant::now();
        let challenges = &mut self.challenges[pool as usize];
        challenges.retain(|c| now.duration_since(c.made) < CHALLENGE_LIFE);
        if challenges.len() >= MAX_CHALLENGES {
            challenges.remove(0);
        }
        let key = SecretKey::random(&mut OsRng);
        let mut nonce = [0u8; 32];
        OsRng.fill_bytes(&mut nonce);
        let public = point(&key.public_key());
        challenges.push(Outstanding {
            nonce,
            key,
            made: now,
        });
        Challenge { public, nonce }
    }

    /// The secret that was sealed to the challenge `nonce` names. The
    /// challenge is spent, whatever was in the box.
    fn sealed_secret(&mut self, pool: Pool, nonce: &[u8], sealed: &[u8]) -> Result<[u8; 32]> {
        let now = Instant::now();
        let challenges = &mut self.challenges[pool as usize];
        let index = challenges
            .iter()
            .position(|c| c.nonce[..] == *nonce && now.duration_since(c.made) < CHALLENGE_LIFE)
            .ok_or("the sign-in took too long; try again")?;
        let challenge = challenges.remove(index);
        open_box(&challenge.key, &challenge.nonce, UNLOCK_BOX, sealed)
            .and_then(|secret| <[u8; 32]>::try_from(secret).ok())
            .ok_or_else(|| WRONG.to_string())
    }

    fn slowed(&self) -> Result<()> {
        match self.not_before {
            Some(when) if Instant::now() < when => Err(format!(
                "too many wrong tries; wait {} seconds",
                when.duration_since(Instant::now()).as_secs() + 1
            )),
            _ => Ok(()),
        }
    }

    fn wrong(&mut self) -> String {
        self.failures += 1;
        if self.failures >= FREE_TRIES {
            let wait = 1u64 << (self.failures - FREE_TRIES).min(6);
            self.not_before = Some(Instant::now() + Duration::from_secs(wait));
        }
        WRONG.to_string()
    }

    fn right(&mut self) {
        self.failures = 0;
        self.not_before = None;
    }

    /// `M`, if `secret` is the unlock secret of the sealed admin
    /// `credential`.
    fn master_of(&self, credential: &[u8], secret: &[u8; 32]) -> Option<[u8; 32]> {
        let file = self.file.as_ref()?;
        let id = hex(credential);
        let admin = file.admins.iter().find(|a| a.credential == id)?;
        let key = derive_key(secret, ADMIN_INFO);
        let sealed = unhex(admin.sealed.as_ref()?).ok()?;
        let master = <[u8; 32]>::try_from(open_box(&key, credential, MASTER_BOX, &sealed)?).ok()?;
        (hex(&check_of(&master)) == file.check).then_some(master)
    }

    /// A sign-in: the passkey `credential` (enrolled as `name`; x-admin
    /// says so) presents its unlock secret, sealed to a challenge.
    pub fn unlock(&mut self, name: &str, touch: &Touch) -> Result<Unlock> {
        self.slowed()?;
        let secret = match self.sealed_secret(Pool::SignIn, touch.nonce, touch.sealed) {
            Ok(secret) => secret,
            Err(e) => {
                if e == WRONG {
                    return Err(self.wrong());
                }
                return Err(e);
            }
        };
        self.unlock_with_secret(touch.credential, name, &secret)
    }

    /// [`NodeVault::unlock`] with the secret itself: for a development
    /// node (`--dev-vault-secret`) and for tests.
    pub fn unlock_with_secret(
        &mut self,
        credential: &[u8],
        name: &str,
        secret: &[u8; 32],
    ) -> Result<Unlock> {
        self.slowed()?;
        if let Some(reason) = &self.damaged {
            return Err(reason.clone());
        }
        if credential.is_empty() || credential.len() > 1023 {
            return Err("not a credential id".to_string());
        }
        let id = hex(credential);
        let key = derive_key(secret, ADMIN_INFO);
        let public = hex(&point(&key.public_key()));
        let Some(file) = &mut self.file else {
            // The first admin's first sign-in makes the vault.
            let mut master = [0u8; 32];
            OsRng.fill_bytes(&mut master);
            let sealed = seal_box(&key.public_key(), credential, MASTER_BOX, &master);
            self.file = Some(File {
                version: 1,
                check: hex(&check_of(&master)),
                admins: vec![Admin {
                    credential: id,
                    name: name.to_string(),
                    public,
                    sealed: Some(hex(&sealed)),
                }],
                ..File::default()
            });
            self.set_master(Some(master));
            self.save()?;
            self.right();
            return Ok(Unlock::Made);
        };
        if file.removed.contains(&id) {
            return Err(REMOVED.to_string());
        }
        match file.admins.iter().find(|a| a.credential == id).cloned() {
            None => {
                file.admins.push(Admin {
                    credential: id,
                    name: name.to_string(),
                    public,
                    sealed: None,
                });
                self.save()?;
                Ok(Unlock::Waiting)
            }
            Some(admin) if admin.sealed.is_none() => {
                // (It may have been enrolled again since: its key of now.)
                if admin.public != public {
                    let entry = file
                        .admins
                        .iter_mut()
                        .find(|a| a.credential == id)
                        .expect("found");
                    entry.public = public;
                    self.save()?;
                }
                Ok(Unlock::Waiting)
            }
            Some(_) => match self.master_of(credential, secret) {
                Some(master) => {
                    self.right();
                    if self.master.is_none() {
                        self.set_master(Some(master));
                        self.open_imported()?;
                    }
                    Ok(Unlock::Unlocked)
                }
                None => Err(self.wrong()),
            },
        }
    }

    /// A test node's unlock (`psinode --insecure-test-mode`): no passkey
    /// was touched, the value is [`INSECURE_TEST_SECRET`] or a test's own.
    /// The vault says so in its state from then on, until the process
    /// ends, and asks no admin's touch for what an admin does
    /// ([`NodeVault::proven`]): there is no passkey to touch, and what a
    /// touch guards is behind a constant here.
    ///
    /// A vault that a passkey made is not unlocked by it (`Waiting`: the
    /// test admin was added and waits to be approved, like any other new
    /// admin), and then nothing is waived.
    pub fn unlock_for_development(&mut self, secret: &[u8; 32]) -> Result<Unlock> {
        let unlocked = self.unlock_with_secret(b"dev", "development", secret)?;
        self.development = !matches!(unlocked, Unlock::Waiting);
        Ok(unlocked)
    }

    /// Forgets everything in memory: the keys, every grant, and every
    /// challenge an admin's touch could still be presented for (a touch
    /// made before the lock does nothing after the next unlock). A
    /// sign-in's challenges stay: one is what unlocks the vault again.
    pub fn lock(&mut self) {
        self.grants.clear();
        self.challenges[Pool::Touch as usize].clear();
        if let Some(master) = &mut self.master {
            master.fill(0);
        }
        self.set_master(None);
        self.development = false;
        self.module.handle(&Request {
            method: method::LOCK.into(),
            ..Request::default()
        });
    }

    fn master(&self) -> Result<&[u8; 32]> {
        self.master.as_ref().ok_or_else(|| match self.file {
            Some(_) => LOCKED.to_string(),
            None => "the node has no vault yet".to_string(),
        })
    }

    /// The vault is unlocked and `touch` is a sealed admin's, just now.
    fn proven(&mut self, touch: &Touch) -> Result<()> {
        self.slowed()?;
        let master = *self.master()?;
        if self.development {
            // A test node (`unlock_for_development`): no touch is asked.
            return Ok(());
        }
        let secret = match self.sealed_secret(Pool::Touch, touch.nonce, touch.sealed) {
            Ok(secret) => secret,
            Err(e) if e == WRONG => return Err(self.wrong()),
            Err(e) => return Err(e),
        };
        match self.master_of(touch.credential, &secret) {
            Some(theirs) if theirs == master => {
                self.right();
                Ok(())
            }
            _ => Err(self.wrong()),
        }
    }

    /// An admin gives a waiting passkey the master key.
    pub fn approve(&mut self, touch: &Touch, credential: &[u8]) -> Result<()> {
        self.proven(touch)?;
        let master = *self.master()?;
        let id = hex(credential);
        let file = self.file.as_mut().expect("unlocked");
        if let Some(index) = file.removed.iter().position(|r| *r == id) {
            // A removed passkey is let back in two steps: this one lets
            // it ask again; its next sign-in waits, and is approved.
            file.removed.remove(index);
            return self.save();
        }
        let admin = file
            .admins
            .iter_mut()
            .find(|a| a.credential == id)
            .ok_or("no such passkey is waiting")?;
        if admin.sealed.is_some() {
            return Err("that passkey unlocks the vault already".to_string());
        }
        let public = PublicKey::from_sec1_bytes(&unhex(&admin.public)?)
            .map_err(|_| "the vault's file is damaged".to_string())?;
        admin.sealed = Some(hex(&seal_box(&public, credential, MASTER_BOX, &master)));
        self.save()
    }

    /// An admin takes a passkey's copy of the master key away (or forgets
    /// one that is waiting). Not the last copy.
    pub fn remove_admin(&mut self, touch: &Touch, credential: &[u8]) -> Result<()> {
        self.proven(touch)?;
        let id = hex(credential);
        let file = self.file.as_mut().expect("unlocked");
        let index = file
            .admins
            .iter()
            .position(|a| a.credential == id)
            .ok_or("no such passkey")?;
        let others = file
            .admins
            .iter()
            .filter(|a| a.sealed.is_some() && a.credential != id)
            .count();
        if file.admins[index].sealed.is_some() && others == 0 {
            return Err("this is the only passkey that unlocks the vault".to_string());
        }
        file.admins.remove(index);
        file.removed.push(id);
        self.save()
    }

    fn entry(&self, label: &str) -> Result<&KeyEntry> {
        self.file
            .as_ref()
            .and_then(|f| f.keys.get(label))
            .ok_or_else(|| format!("the vault has no key {label}"))
    }

    fn derived(&self, label: &str, epoch: u32) -> Result<SecretKey> {
        Ok(derive_key(
            self.master()?,
            &format!("{KEY_INFO}\0p256\0{label}\0{epoch}"),
        ))
    }

    /// The node's own: the key `label` exists from here on (a P-256 key
    /// the vault makes, at epoch 0). Nothing if it does already.
    pub fn ensure_key(&mut self, label: &str) -> Result<()> {
        self.master()?;
        if !valid_label(label) {
            return Err(format!("{label} is not a name in the vault"));
        }
        let file = self.file.as_mut().expect("unlocked");
        if file.keys.contains_key(label) || file.imported.contains_key(label) {
            return Ok(());
        }
        file.keys.insert(
            label.to_string(),
            KeyEntry {
                curve: "p256".into(),
                epoch: 0,
                prepared: false,
            },
        );
        self.save()
    }

    fn is_imported(&self, label: &str) -> bool {
        self.file
            .as_ref()
            .is_some_and(|f| f.imported.contains_key(label))
    }

    fn of_module(&mut self, method: &str, label: &str, bytes: &[u8]) -> Result<Reply> {
        let reply = self.module.handle(&Request {
            method: method.into(),
            name: module_name(label),
            bytes: bytes.to_vec(),
            ..Request::default()
        });
        match reply.error {
            Some(error) => Err(error),
            None => Ok(reply),
        }
    }

    /// The public key of `label` as DER (what a claim holds): of the epoch
    /// that signs, or of `epoch`: that one, or the next if it is prepared.
    pub fn spki(&mut self, label: &str, epoch: Option<u32>) -> Result<Vec<u8>> {
        self.master()?;
        if self.is_imported(label) {
            return Ok(self.of_module(method::SPKI, label, &[])?.bytes);
        }
        let epoch = self.epoch_for(label, epoch)?;
        let key = self.derived(label, epoch)?;
        Ok(key
            .public_key()
            .to_public_key_der()
            .map_err(|_| "the public key".to_string())?
            .as_bytes()
            .to_vec())
    }

    fn epoch_for(&self, label: &str, epoch: Option<u32>) -> Result<u32> {
        let entry = self.entry(label)?;
        match epoch {
            None => Ok(entry.epoch),
            Some(e) if e == entry.epoch || (entry.prepared && e == entry.epoch + 1) => Ok(e),
            Some(e) => Err(format!("{label} has no epoch {e}")),
        }
    }

    /// The epoch of `label` that signs, and whether the next is prepared.
    pub fn epoch(&self, label: &str) -> Result<(u32, bool)> {
        self.master()?;
        if self.is_imported(label) {
            return Ok((0, false));
        }
        let entry = self.entry(label)?;
        Ok((entry.epoch, entry.prepared))
    }

    /// The signature of a SHA-256 digest: r and s, s in the lower half,
    /// deterministic (RFC 6979).
    pub fn sign(&mut self, label: &str, epoch: Option<u32>, digest: &[u8]) -> Result<Vec<u8>> {
        self.master()?;
        if digest.len() != 32 {
            return Err("a digest is 32 bytes".to_string());
        }
        if self.is_imported(label) {
            return Ok(self.of_module(method::SIGN, label, digest)?.bytes);
        }
        let epoch = self.epoch_for(label, epoch)?;
        let key = self.derived(label, epoch)?;
        let signature: Signature = SigningKey::from(&key)
            .sign_prehash(digest)
            .map_err(|_| "signing".to_string())?;
        Ok(signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec())
    }

    /// A key of the node's own that signs for an ACCOUNT (the producer's
    /// account and its recovery partner, until the person's passkey takes
    /// the account over): its public key, the key made at the first ask.
    /// Never the block-signing key, which signs blocks and nothing else.
    pub fn account_key(&mut self, label: &str) -> Result<Vec<u8>> {
        account_label(label)?;
        self.ensure_key(label)?;
        self.spki(label, None)
    }

    /// One digest signed by each of `labels` (separated by commas), the
    /// signatures one after the other, after an admin's touch: the node
    /// acts as an account only while an admin is there to say so.
    pub fn sign_as_accounts(
        &mut self,
        touch: &Touch,
        labels: &str,
        digest: &[u8],
    ) -> Result<Vec<u8>> {
        // (what is asked is checked first: a touch is used up by its use)
        let labels: Vec<&str> = labels.split(',').collect();
        for label in &labels {
            account_label(label)?;
        }
        if digest.len() != 32 {
            return Err("a digest is 32 bytes".to_string());
        }
        self.proven(touch)?;
        let mut signatures = Vec::new();
        for label in labels {
            self.entry(label)?;
            signatures.extend(self.sign(label, None, digest)?);
        }
        Ok(signatures)
    }

    /// An admin's touch, spent now on ONE signing to come: of one digest,
    /// by the key of each account of `labels` (`node.account.<name>`,
    /// separated by commas; the grant is for exactly this list in this
    /// order), for `purpose`, bound to `binding` (a value of the asker's:
    /// the hash of what it will have signed, or of its own record of the
    /// act). Whoever holds the touch afterwards holds
    /// nothing: it is used up here. The grant is kept in memory for
    /// [`GRANT_LIFE`], and is gone at a lock. Another grant of the same
    /// three replaces the first.
    pub fn grant_signature(
        &mut self,
        touch: &Touch,
        label: &str,
        purpose: &str,
        binding: &[u8],
    ) -> Result<()> {
        // (what is asked is checked first: a touch is used up by its use)
        for one in label.split(',') {
            account_label(one)?;
        }
        if !valid_purpose(purpose) {
            return Err(
                "a grant's purpose is 1 to 64 lower-case letters, digits and -".to_string(),
            );
        }
        let binding = <[u8; 32]>::try_from(binding)
            .map_err(|_| "a grant's binding is 32 bytes".to_string())?;
        self.master()?;
        for one in label.split(',') {
            self.entry(one)?;
        }
        self.proven(touch)?;
        let now = Instant::now();
        self.grants.retain(|g| {
            now.duration_since(g.made) < GRANT_LIFE
                && !(g.label == label && g.purpose == purpose && g.binding == binding)
        });
        if self.grants.len() >= MAX_GRANTS {
            self.grants.remove(0);
        }
        self.grants.push(Grant {
            label: label.to_string(),
            purpose: purpose.to_string(),
            binding,
            made: now,
        });
        Ok(())
    }

    /// The one signing of a grant: `digest` signed by each of `label` (the
    /// signatures one after the other, in that order), if an admin
    /// granted exactly this list, purpose and binding less than
    /// [`GRANT_LIFE`] ago and it has not been used. The grant is used up.
    /// No touch: the grant is the touch. That `digest` is what the grant
    /// was made for is the asker's to see to (x-admin's service, which
    /// builds what it signs); the vault holds it to the three it was told.
    pub fn sign_granted(
        &mut self,
        label: &str,
        purpose: &str,
        binding: &[u8],
        digest: &[u8],
    ) -> Result<Vec<u8>> {
        self.master()?;
        if digest.len() != 32 {
            return Err("a digest is 32 bytes".to_string());
        }
        let now = Instant::now();
        self.grants
            .retain(|g| now.duration_since(g.made) < GRANT_LIFE);
        let index = self
            .grants
            .iter()
            .position(|g| g.label == label && g.purpose == purpose && g.binding[..] == *binding)
            .ok_or("no admin granted this signature, or the grant was used or is too old")?;
        let grant = self.grants.remove(index);
        let mut signatures = Vec::new();
        for one in grant.label.split(',') {
            signatures.extend(self.sign(one, None, digest)?);
        }
        Ok(signatures)
    }

    /// For a test of a grant's life: every grant is `by` older.
    #[cfg(test)]
    fn age_grants(&mut self, by: Duration) {
        for grant in &mut self.grants {
            grant.made = grant.made.checked_sub(by).expect("a clock that old");
        }
    }

    /// HMAC-SHA256 of `data` under the MAC key of `label` (made from `M`;
    /// nothing is stored for it).
    pub fn mac(&self, label: &str, data: &[u8]) -> Result<[u8; 32]> {
        let master = self.master()?;
        if !valid_label(label) {
            return Err(format!("{label} is not a name in the vault"));
        }
        let key = hkdf32(master, &[], format!("{MAC_INFO}\0{label}").as_bytes());
        let mut mac = <HmacSha256 as Mac>::new_from_slice(&key).expect("any key length");
        mac.update(data);
        Ok(mac.finalize().into_bytes().into())
    }

    /// Rotation, first step: the next epoch's public key can be read.
    pub fn prepare(&mut self, touch: &Touch, label: &str) -> Result<()> {
        self.proven(touch)?;
        if self.is_imported(label) {
            return Err(format!(
                "{label} was taken in; the vault does not make its next key"
            ));
        }
        self.entry(label)?;
        self.file
            .as_mut()
            .expect("unlocked")
            .keys
            .get_mut(label)
            .expect("checked")
            .prepared = true;
        self.save()
    }

    /// Rotation, second step: the prepared epoch signs.
    pub fn activate(&mut self, touch: &Touch, label: &str) -> Result<()> {
        self.proven(touch)?;
        let entry = self.entry(label)?.clone();
        if !entry.prepared {
            return Err(format!("{label} has no prepared key"));
        }
        let slot = self
            .file
            .as_mut()
            .expect("unlocked")
            .keys
            .get_mut(label)
            .expect("checked");
        slot.epoch = entry.epoch + 1;
        slot.prepared = false;
        self.save()
    }

    fn secret_cipher(&self, label: &str) -> Result<Aes256Gcm> {
        let key = hkdf32(
            self.master()?,
            &[],
            format!("{SECRET_INFO}\0{label}").as_bytes(),
        );
        Ok(Aes256Gcm::new_from_slice(&key).expect("32 bytes"))
    }

    /// An admin stores a secret that somebody else holds too.
    pub fn set_secret(&mut self, touch: &Touch, label: &str, value: &[u8]) -> Result<()> {
        self.proven(touch)?;
        self.put_secret(label, value)
    }

    /// A typed secret set with no admin's touch: only on a vault that was
    /// unlocked for development (nobody signed in to it), which is what
    /// the tester's vault is. An empty value takes the secret away.
    pub fn set_secret_for_development(&mut self, label: &str, value: &[u8]) -> Result<()> {
        if !self.development || self.master.is_none() {
            return Err(
                "a secret is set without a passkey only in a vault unlocked for development"
                    .to_string(),
            );
        }
        if value.is_empty() {
            self.file.as_mut().expect("unlocked").secrets.remove(label);
            return self.save();
        }
        self.put_secret(label, value)
    }

    fn put_secret(&mut self, label: &str, value: &[u8]) -> Result<()> {
        if !valid_label(label) {
            return Err(format!("{label} is not a name in the vault"));
        }
        if value.is_empty() || value.len() > 4096 {
            return Err("a secret is 1 to 4096 bytes".to_string());
        }
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let sealed = self
            .secret_cipher(label)?
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: value,
                    aad: label.as_bytes(),
                },
            )
            .expect("AES-GCM of a short message");
        self.file.as_mut().expect("unlocked").secrets.insert(
            label.to_string(),
            SealedSecret {
                nonce: hex(&nonce),
                ciphertext: hex(&sealed),
            },
        );
        self.save()
    }

    pub fn remove_secret(&mut self, touch: &Touch, label: &str) -> Result<()> {
        self.proven(touch)?;
        if self
            .file
            .as_mut()
            .expect("unlocked")
            .secrets
            .remove(label)
            .is_none()
        {
            return Err(format!("the vault has no secret {label}"));
        }
        self.save()
    }

    /// The secret at `label`, or nothing. For the service that owns it.
    pub fn secret(&self, label: &str) -> Result<Option<Vec<u8>>> {
        let cipher = self.secret_cipher(label)?;
        let Some(sealed) = self.file.as_ref().expect("unlocked").secrets.get(label) else {
            return Ok(None);
        };
        let nonce = unhex(&sealed.nonce)?;
        if nonce.len() != 12 {
            return Err("the vault's file is damaged".to_string());
        }
        cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &unhex(&sealed.ciphertext)?,
                    aad: label.as_bytes(),
                },
            )
            .map(Some)
            .map_err(|_| "the vault's file is damaged".to_string())
    }

    fn import_passphrase(&self, label: &str) -> Result<String> {
        Ok(hex(&hkdf32(
            self.master()?,
            &[],
            format!("{IMPORT_INFO}\0{label}").as_bytes(),
        )))
    }

    /// An admin gives the vault a key that exists (PEM, or WIF): `label`
    /// is that key from here on, kept as the vault module keeps a key.
    pub fn import(&mut self, touch: &Touch, label: &str, text: &str) -> Result<()> {
        self.proven(touch)?;
        self.take_in(label, text)
    }

    fn take_in(&mut self, label: &str, text: &str) -> Result<()> {
        if !valid_label(label) {
            return Err(format!("{label} is not a name in the vault"));
        }
        if text.trim().is_empty() {
            return Err("no key was given".to_string());
        }
        let mut entropy = vec![0u8; 60];
        OsRng.fill_bytes(&mut entropy);
        let reply = self.module.handle(&Request {
            method: method::SEAL.into(),
            name: module_name(label),
            passphrase: self.import_passphrase(label)?,
            text: text.into(),
            entropy,
            ..Request::default()
        });
        if let Some(error) = reply.error {
            return Err(error);
        }
        let file = self.file.as_mut().expect("unlocked");
        file.keys.remove(label);
        file.imported.insert(label.to_string(), hex(&reply.file));
        self.save()
    }

    fn open_imported(&mut self) -> Result<()> {
        let imported = self.file.as_ref().expect("a vault").imported.clone();
        for (label, file) in imported {
            let reply = self.module.handle(&Request {
                method: method::OPEN.into(),
                name: module_name(&label),
                passphrase: self.import_passphrase(&label)?,
                file: unhex(&file)?,
                ..Request::default()
            });
            if let Some(error) = reply.error {
                return Err(format!("{label}: {error}"));
            }
        }
        Ok(())
    }

    /// An admin moves a key to another vault: its text (PKCS #8 PEM),
    /// sealed to `recipient` (a point, 65 bytes) with the label as
    /// context. Never in the clear.
    pub fn export(&mut self, touch: &Touch, label: &str, recipient: &[u8]) -> Result<Vec<u8>> {
        self.proven(touch)?;
        let recipient = PublicKey::from_sec1_bytes(recipient)
            .map_err(|_| "not a P-256 public key".to_string())?;
        let text = if self.is_imported(label) {
            let file = unhex(&self.file.as_ref().expect("unlocked").imported[label])?;
            let reply = self.module.handle(&Request {
                method: method::EXPORT.into(),
                name: module_name(label),
                passphrase: self.import_passphrase(label)?,
                text: "pem".into(),
                file,
                ..Request::default()
            });
            match reply.error {
                Some(error) => return Err(error),
                None => reply.text,
            }
        } else {
            let epoch = self.entry(label)?.epoch;
            self.derived(label, epoch)?
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|_| "the key's text".to_string())?
                .to_string()
        };
        Ok(seal_box(
            &recipient,
            label.as_bytes(),
            EXPORT_BOX,
            text.as_bytes(),
        ))
    }

    /// What [`NodeVault::export`] sealed, for the holder of `recipient`.
    pub fn open_export(recipient: &SecretKey, label: &str, sealed: &[u8]) -> Option<String> {
        String::from_utf8(open_box(recipient, label.as_bytes(), EXPORT_BOX, sealed)?).ok()
    }

    pub fn view(&mut self) -> View {
        let state = match self.state() {
            State::None if self.damaged.is_some() => "damaged",
            State::None => "none",
            State::Locked => "locked",
            State::Unlocked => "unlocked",
        };
        let Some(file) = self.file.clone() else {
            return View {
                state,
                development: false,
                admins: Vec::new(),
                keys: Vec::new(),
                secrets: Vec::new(),
            };
        };
        let admins = file
            .admins
            .iter()
            .map(|a| AdminView {
                credential: a.credential.clone(),
                name: a.name.clone(),
                sealed: a.sealed.is_some(),
            })
            .collect();
        let mut keys = Vec::new();
        let mut secrets = Vec::new();
        if self.master.is_some() {
            for (label, entry) in &file.keys {
                keys.push(KeyView {
                    label: label.clone(),
                    curve: entry.curve.clone(),
                    epoch: entry.epoch,
                    prepared: entry.prepared,
                    imported: false,
                    public: self
                        .spki(label, None)
                        .map(|der| hex(&der))
                        .unwrap_or_default(),
                });
            }
            for label in file.imported.keys() {
                keys.push(KeyView {
                    label: label.clone(),
                    curve: String::new(),
                    epoch: 0,
                    prepared: false,
                    imported: true,
                    public: self
                        .spki(label, None)
                        .map(|der| hex(&der))
                        .unwrap_or_default(),
                });
            }
            secrets = file.secrets.keys().cloned().collect();
        }
        View {
            state,
            development: self.development && self.master.is_some(),
            admins,
            keys,
            secrets,
        }
    }
}

/// The methods of the host function `vault`, beyond the module's own
/// names (`spki`, `sign`, `unlocked`, `lock`): `psinode/VAULT.md`,
/// sections 6 and 7, which say what each field of the request carries.
pub mod node_method {
    pub const MAC: &str = "mac";
    pub const SECRET: &str = "secret";
    pub const EPOCH: &str = "epoch";
    pub const CHALLENGE: &str = "challenge";
    pub const UNLOCK: &str = "unlock";
    pub const STATE: &str = "state";
    pub const APPROVE: &str = "approve";
    pub const REMOVE_ADMIN: &str = "remove-admin";
    pub const SET_SECRET: &str = "set-secret";
    pub const REMOVE_SECRET: &str = "remove-secret";
    pub const IMPORT: &str = "import";
    pub const EXPORT: &str = "export";
    pub const PREPARE: &str = "prepare";
    pub const ACTIVATE: &str = "activate";
    pub const ACCOUNT_KEY: &str = "account-key";
    pub const SIGN_AS_ACCOUNTS: &str = "sign-as-accounts";
    pub const GRANT_SIGNATURE: &str = "grant-signature";
    pub const SIGN_GRANTED: &str = "sign-granted";
}

/// The labels of the keys that sign for an account: `node.account.<name>`.
pub const ACCOUNT_KEYS: &str = "node.account.";

fn account_label(label: &str) -> Result<()> {
    match label.strip_prefix(ACCOUNT_KEYS) {
        Some(name) if !name.is_empty() && valid_label(label) => Ok(()),
        _ => Err(format!(
            "{label} is not an account's key: those are {ACCOUNT_KEYS}<name>"
        )),
    }
}

fn valid_purpose(purpose: &str) -> bool {
    (1..=64).contains(&purpose.len())
        && purpose
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What a service is told on a node that has no vault object at all.
pub const NO_VAULT: &str = "the node has no vault yet";

/// The host function's bytes: a packed `Request` in, the packed `Reply`
/// out. Bytes that are no request get a reply that says so.
pub fn handle_packed(
    vault: Option<&mut NodeVault>,
    caller: &str,
    admin: bool,
    request: &[u8],
) -> Vec<u8> {
    let reply = match (psio::from_pssz::<Request>(request), vault) {
        (Err(_), _) => Reply {
            error: Some("not a request to the vault".to_string()),
            ..Reply::default()
        },
        (Ok(_), None) => no_vault(),
        (Ok(request), Some(vault)) => vault.handle(caller, admin, &request),
    };
    psio::to_pssz(&reply)
}

/// The reply of a node that has no vault to ask.
pub fn no_vault() -> Reply {
    Reply {
        error: Some(NO_VAULT.to_string()),
        ..Reply::default()
    }
}

fn epoch_of(text: &str) -> Result<Option<u32>> {
    if text.is_empty() {
        return Ok(None);
    }
    text.parse()
        .map(Some)
        .map_err(|_| "not an epoch".to_string())
}

impl NodeVault {
    /// The host function: `caller` (a node-local service's account) asks.
    /// A service names what is its own: the node puts `<caller>.` before
    /// `name`. `admin` (the caller is x-admin): the admin methods too,
    /// with whole labels. Never fails: the reply says why not.
    pub fn handle(&mut self, caller: &str, admin: bool, request: &Request) -> Reply {
        match self.step(caller, admin, request) {
            Ok(reply) => reply,
            Err(error) => Reply {
                error: Some(error),
                ..Reply::default()
            },
        }
    }

    fn step(&mut self, caller: &str, admin: bool, r: &Request) -> Result<Reply> {
        use node_method as m;
        if let Some(reason) = &self.damaged {
            return Err(reason.clone());
        }
        // `node.` is the node's own (its block-signing key, its identity):
        // no service has those names, whatever account it runs as.
        if !admin && caller == "node" {
            return Err(
                "node is the node's own name in the vault: a service does not ask under it"
                    .to_string(),
            );
        }
        let own = format!("{caller}.{}", r.name);
        let reply = Reply::default();
        match r.method.as_str() {
            method::UNLOCKED => {
                return Ok(Reply {
                    flag: self.state() == State::Unlocked,
                    ..reply
                })
            }
            method::SPKI => {
                self.ensure_key(&own)?;
                return Ok(Reply {
                    bytes: self.spki(&own, epoch_of(&r.text)?)?,
                    ..reply
                });
            }
            method::SIGN => {
                self.ensure_key(&own)?;
                return Ok(Reply {
                    bytes: self.sign(&own, epoch_of(&r.text)?, &r.bytes)?,
                    ..reply
                });
            }
            m::MAC => {
                return Ok(Reply {
                    bytes: self.mac(&own, &r.bytes)?.to_vec(),
                    ..reply
                })
            }
            m::SECRET => {
                let secret = self.secret(&own)?;
                return Ok(Reply {
                    flag: secret.is_some(),
                    bytes: secret.unwrap_or_default(),
                    ..reply
                });
            }
            m::EPOCH => {
                self.ensure_key(&own)?;
                let (epoch, prepared) = self.epoch(&own)?;
                return Ok(Reply {
                    text: epoch.to_string(),
                    flag: prepared,
                    ..reply
                });
            }
            _ => {}
        }
        if !admin {
            return Err(format!(
                "{} is not a method a service may ask of the vault",
                r.method
            ));
        }
        // The admin's: `passphrase` is the acting credential's id in hex,
        // `entropy` the challenge's nonce, `file` the box.
        let credential = unhex(&r.passphrase).map_err(|_| "not a credential id".to_string())?;
        let touch = Touch {
            credential: &credential,
            nonce: &r.entropy,
            sealed: &r.file,
        };
        let target = || unhex(&r.text).map_err(|_| "not a credential id".to_string());
        match r.method.as_str() {
            m::CHALLENGE => {
                // `text`: "" for a sign-in, "touch" for an admin's touch.
                let challenge = match r.text.as_str() {
                    "" => self.challenge(),
                    "touch" => self.touch_challenge(),
                    other => return Err(format!("{other} is not a kind of challenge")),
                };
                let mut bytes = challenge.public;
                bytes.extend_from_slice(&challenge.nonce);
                Ok(Reply { bytes, ..reply })
            }
            m::UNLOCK => {
                let text = match self.unlock(&r.name, &touch)? {
                    Unlock::Made => "made",
                    Unlock::Unlocked => "unlocked",
                    Unlock::Waiting => "waiting",
                };
                Ok(Reply {
                    text: text.into(),
                    ..reply
                })
            }
            m::STATE => Ok(Reply {
                text: serde_json::to_string(&self.view()).expect("plain data"),
                ..reply
            }),
            method::LOCK => {
                self.lock();
                Ok(reply)
            }
            m::APPROVE => self.approve(&touch, &target()?).map(|()| reply),
            m::REMOVE_ADMIN => self.remove_admin(&touch, &target()?).map(|()| reply),
            m::SET_SECRET => self.set_secret(&touch, &r.name, &r.bytes).map(|()| reply),
            m::REMOVE_SECRET => self.remove_secret(&touch, &r.name).map(|()| reply),
            m::IMPORT => self.import(&touch, &r.name, &r.text).map(|()| reply),
            m::EXPORT => Ok(Reply {
                bytes: self.export(&touch, &r.name, &r.bytes)?,
                ..reply
            }),
            m::PREPARE => self.prepare(&touch, &r.name).map(|()| reply),
            m::ACTIVATE => self.activate(&touch, &r.name).map(|()| reply),
            m::ACCOUNT_KEY => Ok(Reply {
                bytes: self.account_key(&r.name)?,
                ..reply
            }),
            m::SIGN_AS_ACCOUNTS => Ok(Reply {
                bytes: self.sign_as_accounts(&touch, &r.name, &r.bytes)?,
                ..reply
            }),
            // `name` the labels, `text` the purpose, `bytes` the binding.
            m::GRANT_SIGNATURE => self
                .grant_signature(&touch, &r.name, &r.text, &r.bytes)
                .map(|()| reply),
            // No touch: `name` the labels, `text` the purpose, `entropy`
            // the binding, `bytes` the digest.
            m::SIGN_GRANTED => Ok(Reply {
                bytes: self.sign_granted(&r.name, &r.text, &r.entropy, &r.bytes)?,
                ..reply
            }),
            other => Err(format!("{other} is not a method of the node's vault")),
        }
    }
}

/// One vault for each open database directory of the process, shared by
/// every thread's context of that database (C++ `SharedState`). The second
/// value: why the file cannot be used, the first time it is found so (for
/// the node to log once).
///
/// The vault lives as long as somebody of that database holds it, and no
/// longer: a database that is closed and opened again, or another one
/// made later at the same path (a tester's temporary chains), starts from
/// its file, locked or with no vault. What was unlocked for one opening is
/// not unlocked for the next.
pub fn shared(db: &Path) -> (std::sync::Arc<std::sync::Mutex<NodeVault>>, Option<String>) {
    use std::sync::{Arc, Mutex, OnceLock, Weak};
    static VAULTS: OnceLock<Mutex<BTreeMap<PathBuf, Weak<Mutex<NodeVault>>>>> = OnceLock::new();
    let mut vaults = VAULTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    vaults.retain(|_, vault| vault.strong_count() > 0);
    if let Some(vault) = vaults.get(db).and_then(Weak::upgrade) {
        return (vault, None);
    }
    let (vault, reason) = NodeVault::open_or_damaged(db);
    let vault = Arc::new(Mutex::new(vault));
    vaults.insert(db.to_path_buf(), Arc::downgrade(&vault));
    (vault, reason)
}

/// The module's name for a key: it takes letters, digits, `-` and `_`,
/// and a label has no `_`, so this is one name for one label.
fn module_name(label: &str) -> String {
    label.replace('.', "_")
}

fn check_of(master: &[u8; 32]) -> [u8; 32] {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(master).expect("any key length");
    mac.update(CHECK_INFO);
    mac.finalize().into_bytes().into()
}

#[cfg(test)]
mod tests;
