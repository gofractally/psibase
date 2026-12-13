//! WHAT `x-files` AND ITS CLIENTS SAY TO EACH OTHER (`../../XFILES.md`):
//! the records as they cross (pssz), the bytes each signature is over,
//! and the checks each end makes. ONE copy, used by the node's service,
//! by the Files app's client plugin and by the Hosts app's: what one end
//! signs is, byte for byte, what the other checks.
//!
//! TWO KINDS OF SIGNATURE, never mixed:
//! - THE HOST'S, under the key in its `hosts` row (secp256k1; r‖s, low s)
//!   over `sha256(tag ‖ pssz(record))` with a tag for each use
//!   ([`CHALLENGE_TAG`], [`ACK_TAG`]).
//! - THE ACCOUNT'S, under its signing key IN ONE APP (key roots;
//!   `psibase_app_keys::sign_for`), bound by that function to the network,
//!   the account, the app and a context label that names the record's
//!   type and version ([`context`]). The vault makes it; nothing here does.

use psibase_app_keys as keys;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const VERSION: u32 = 1;
/// The node-local service's account: a host serves it at `x-files.<domain>`.
pub const SERVICE: &str = "x-files";
/// What begins the bytes a host signs in answer to a challenge.
pub const CHALLENGE_TAG: &[u8] = b"psibase/x-files/challenge/v1";
/// What begins the bytes a host signs when it takes a root update.
pub const ACK_TAG: &[u8] = b"psibase/x-files/root-ack/v1";

/// The context labels of the account's signatures and boxes: a record's
/// type and version. A signature for one is a signature for no other, and
/// for nothing else the account's key in the app ever signs.
pub mod context {
    pub const SESSION: &[u8] = b"x-files.Session.v1";
    pub const ROOT: &[u8] = b"x-files.Root.v1";
    /// A file's content key, sealed to the account's own key in the app.
    pub const FILE_KEY: &[u8] = b"x-files.FileKey.v1";
    /// An account's tree at a host (`Tree`), sealed to the account itself.
    pub const TREE: &[u8] = b"x-files.Tree.v1";
}

/// The most a session may last.
pub const MAX_SESSION_MS: u64 = 60 * 60 * 1000;
/// How long a host's nonce may wait for its session statement.
pub const NONCE_MS: u64 = 2 * 60 * 1000;
/// How far a host's clock and a client's may differ in a challenge.
pub const CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;
/// The most a block is: one part of a file (the profile unixfs-v1-2025).
pub const MAX_BLOCK: usize = 1 << 20;
/// How far behind the present a node's head block may be and still vouch
/// for what the chain says (an account's key roots, its own row).
pub const MAX_LAG_MS: u64 = 60 * 1000;
/// Why a host answers 503, in its `X-Files-State` header: a word a client
/// shows in its own plain words.
pub mod state {
    /// Its head block is over `MAX_LAG_MS` old: it cannot vouch for the chain.
    pub const CATCHING_UP: &str = "catching-up";
    /// Its owner has not said which host account it is.
    pub const NOT_SET_UP: &str = "not-set-up";
    pub const NO_CHAIN: &str = "no-chain";
}
/// A file of an account's tree at a host. THE CLIENT'S RECORD: the host
/// holds it sealed and never reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TreeFile {
    /// `folder/name`: no leading `/`, no empty name, no `.` or `..`.
    pub path: String,
    /// The file's own bytes.
    pub size: u64,
    /// The content id of the file's PLAIN bytes (`unixfs-v1-2025`, text):
    /// what says two copies are the same file, wherever they are kept.
    pub cid: String,
    /// The file's content key sealed to the account (`context::FILE_KEY`);
    /// empty: the file is stored unsealed and the host can read it.
    pub sealed_key: Vec<u8>,
    /// The content ids (binary) of the blocks stored at the host, in order.
    pub parts: Vec<Vec<u8>>,
    /// When it was put here (milliseconds).
    pub time_ms: u64,
}

/// An account's tree at a host: every file it keeps there. Sealed to the
/// account under `context::TREE`, it is ONE block (at most `MAX_BLOCK`
/// sealed), and that block's content id is the account's root.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tree {
    pub version: u32,
    /// In the order of their paths, each path once.
    pub files: Vec<TreeFile>,
}

/// Why `tree` is not one, in words; `None`: it is.
pub fn tree_fault(tree: &Tree) -> Option<&'static str> {
    if tree.version != VERSION {
        return Some("a tree of a version this code does not know");
    }
    let mut last: Option<&str> = None;
    for file in &tree.files {
        if file.path.is_empty() || file.path.len() > 1024 || file.path.split('/').any(|name| name.is_empty() || name == "." || name == "..") {
            return Some("a path that is not one");
        }
        if last.is_some_and(|last| last >= file.path.as_str()) {
            return Some("the files are not in the order of their paths, each once");
        }
        last = Some(&file.path);
        if file.parts.iter().any(|part| cid_parts(part).is_none()) {
            return Some("a part that is not a content id");
        }
        if file.parts.is_empty() != (file.size == 0) {
            return Some("a file's parts do not match its size");
        }
    }
    None
}

/// The most blocks one page of a listing names.
pub const LIST_PAGE: usize = 1000;

/// `GET /whoami`: which account this node says it is. NOT SIGNED: it is
/// the domain's word (its certificate's), and is believed only together
/// with the chain's row for that account and a signed challenge.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WhoAmI {
    pub version: u32,
    /// "": the node's owner has not said which account it is.
    pub account: String,
    /// The domains the account claims on chain, as this node reads them.
    pub domains: Vec<String>,
    /// The node's signing key (33 bytes). The one that counts is the one
    /// in the account's row ON CHAIN; this is for the node's owner to
    /// publish there.
    pub key: Vec<u8>,
    /// The head block this node answered at, and its time.
    pub block: u32,
    pub block_ms: u64,
}

/// `POST /challenge`, the body.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Challenge {
    /// 32 fresh random bytes of the client's.
    pub nonce: Vec<u8>,
    /// The domain the client believes it is talking to (no `x-files.`).
    pub domain: String,
}

/// What the host signs: who it is, at which domain, when, for which
/// question, and the nonce of its own that a session statement must carry.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChallengeSigned {
    pub account: String,
    pub domain: String,
    pub time_ms: u64,
    pub nonce: Vec<u8>,
    /// 16 bytes; good for one session statement within [`NONCE_MS`].
    pub host_nonce: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChallengeAnswer {
    pub signed: ChallengeSigned,
    pub signature: Vec<u8>,
}

/// THE SESSION STATEMENT: "I, `account`, in the app `app`, open a session
/// with the host `host` at `domain`, until `expires_ms`, in answer to
/// `host_nonce`." Signed by the account's key in `app`
/// ([`context::SESSION`]). It names ONE host and ONE domain: no other
/// host takes it, and the host that issued the nonce takes it once.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Session {
    pub host: String,
    pub domain: String,
    pub account: String,
    pub app: String,
    pub expires_ms: u64,
    pub host_nonce: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SessionRequest {
    pub session: Session,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SessionAnswer {
    /// 32 random bytes: sent as `Authorization: Bearer <hex>`.
    pub token: Vec<u8>,
    pub expires_ms: u64,
    /// The block at which this node read the account's key roots.
    pub block: u32,
    /// The version of the roots it read.
    pub roots_version: u32,
}

/// THE ROOT UPDATE: "my files (in `app`, at this host) are now the tree
/// `root`; this is my update number `sequence`, after the one whose
/// digest is `previous`." Signed by the account ([`context::ROOT`]).
/// THE PLUGIN BUILDS IT; it signs no bytes anybody hands it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Root {
    pub account: String,
    pub app: String,
    pub host: String,
    pub domain: String,
    /// The content id of the tree's root block (36 bytes), or empty: no files.
    pub root: Vec<u8>,
    /// 1 for the first; each update is the last one's plus one.
    pub sequence: u64,
    /// What the account says it keeps under the root.
    pub bytes: u64,
    pub files: u32,
    pub time_ms: u64,
    /// [`root_digest`] of the update before; 32 zero bytes for the first.
    pub previous: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RootUpdate {
    pub root: Root,
    pub signature: Vec<u8>,
}

/// The host took the update: the statement, the account's signature, and
/// the host's over both with its own time and what IT measures as stored.
/// This pair of signatures is what a receipt will be built on.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RootAck {
    pub root: Root,
    pub signature: Vec<u8>,
    pub host_time_ms: u64,
    /// The bytes of the account's blocks in this app, as the host counts.
    pub host_bytes: u64,
    pub host_signature: Vec<u8>,
}

/// `GET /stats`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stats {
    pub account: String,
    pub app: String,
    /// What the host holds for the account in this app.
    pub bytes: u64,
    pub blocks: u32,
    /// As the account's last root update said.
    pub files: u32,
    /// The last update the host took, or none.
    pub root: Option<RootAck>,
    /// The host's prices as its row on chain has them at `block`.
    pub storage_price: u64,
    pub net_price: u64,
    pub cpu_price: u64,
    pub credit_limit: u64,
    /// This period (a calendar month, UTC; `period` is year * 100 + month).
    pub period: u32,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub requests: u64,
    /// Byte-milliseconds stored this period: the sum over time of `bytes`.
    /// Storage is billed by time; this is what a bill is computed from.
    pub byte_ms: u128,
    pub block: u32,
    /// The most bytes the host keeps for one account in one app.
    pub quota: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BlockRef {
    /// The content id (36 bytes).
    pub cid: Vec<u8>,
    pub size: u32,
}

/// `GET /blocks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BlockList {
    pub blocks: Vec<BlockRef>,
    pub more: bool,
}

// ---- content ids -----------------------------------------------------------

pub const CODEC_RAW: u8 = 0x55;
pub const CODEC_DAG_PB: u8 = 0x70;

/// A content id as bytes: version 1, the codec, sha2-256, 32 bytes.
pub fn cid_bytes(codec: u8, digest: &[u8; 32]) -> Vec<u8> {
    let mut out = vec![1, codec, 0x12, 0x20];
    out.extend_from_slice(digest);
    out
}

/// The codec and digest of a content id this profile has; None otherwise.
pub fn cid_parts(cid: &[u8]) -> Option<(u8, [u8; 32])> {
    if cid.len() != 36 || cid[0] != 1 || (cid[1] != CODEC_RAW && cid[1] != CODEC_DAG_PB) || cid[2] != 0x12 || cid[3] != 0x20 {
        return None;
    }
    Some((cid[1], cid[4..].try_into().ok()?))
}

const B32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// "bafkrei…": base32, lower case, no padding.
pub fn cid_text(cid: &[u8]) -> String {
    let mut out = String::from("b");
    let (mut acc, mut bits) = (0u32, 0);
    for byte in cid {
        acc = (acc << 8) | *byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn cid_from_text(text: &str) -> Option<Vec<u8>> {
    let body = text.strip_prefix('b')?;
    let mut out = Vec::with_capacity(36);
    let (mut acc, mut bits) = (0u32, 0);
    for c in body.bytes() {
        let v = B32.iter().position(|x| *x == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    // (No stray bits: one text for one id.)
    if acc & ((1 << bits) - 1) != 0 || cid_text(&out) != text {
        return None;
    }
    cid_parts(&out).map(|_| out)
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes.iter().flat_map(|b| [DIGITS[(b >> 4) as usize] as char, DIGITS[(b & 15) as usize] as char]).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

// ---- what is signed --------------------------------------------------------

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    keys::sha256(bytes)
}

fn tagged(tag: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update(tag);
    for part in parts {
        hash.update((part.len() as u32).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

/// What the host's signature of a challenge is over.
pub fn challenge_digest(signed: &ChallengeSigned) -> [u8; 32] {
    tagged(CHALLENGE_TAG, &[&psio::to_pssz(signed)])
}

/// The digest the account signs for a session ([`context::SESSION`]).
pub fn session_digest(session: &Session) -> [u8; 32] {
    sha256(&psio::to_pssz(session))
}

/// The digest the account signs for a root update ([`context::ROOT`]);
/// also what the next update's `previous` is.
pub fn root_digest(root: &Root) -> [u8; 32] {
    sha256(&psio::to_pssz(root))
}

/// What the host's signature of an update it took is over.
pub fn ack_digest(root: &Root, signature: &[u8], host_time_ms: u64, host_bytes: u64) -> [u8; 32] {
    tagged(ACK_TAG, &[&psio::to_pssz(root), signature, &host_time_ms.to_le_bytes(), &host_bytes.to_le_bytes()])
}

// ---- the host's key --------------------------------------------------------

/// The public key (33 bytes) of a host secret; None: not a secret.
pub fn host_public(secret: &[u8]) -> Option<[u8; 33]> {
    let key = k256::ecdsa::SigningKey::from_slice(secret).ok()?;
    key.verifying_key().to_encoded_point(true).as_bytes().try_into().ok()
}

/// r‖s, 64 bytes, low s, RFC 6979.
pub fn host_sign(secret: &[u8], digest: &[u8; 32]) -> Option<Vec<u8>> {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    let key = k256::ecdsa::SigningKey::from_slice(secret).ok()?;
    let signature: k256::ecdsa::Signature = key.sign_prehash(digest).ok()?;
    let signature = signature.normalize_s().unwrap_or(signature);
    Some(signature.to_bytes().to_vec())
}

pub fn host_verify(key: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    if key.len() != 33 || signature.len() != 64 {
        return false;
    }
    let (Ok(key), Ok(signature)) = (k256::ecdsa::VerifyingKey::from_sec1_bytes(key), k256::ecdsa::Signature::from_slice(signature)) else { return false };
    signature.normalize_s().is_none() && key.verify_prehash(digest, &signature).is_ok()
}

// ---- the checks ------------------------------------------------------------

/// An account's or an app's number; None for what is not a name.
pub fn number_of(name: &str) -> Option<u64> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return None;
    }
    Some(psibase_names::account_number_from_str(name)).filter(|n| *n != 0)
}

/// THE CLIENT'S CHECK OF A CHALLENGE'S ANSWER. `host`, `key`: the account
/// that claims `domain` ON CHAIN and the key of its row, as the client
/// read them from its own network node, never from the host. `nonce`:
/// what the client sent. Why not, in words; `Ok` only when the node at
/// the domain holds that key now.
pub fn check_challenge(answer: &ChallengeAnswer, host: &str, domain: &str, key: &[u8], nonce: &[u8], now_ms: u64) -> Result<(), &'static str> {
    let signed = &answer.signed;
    if key.len() != 33 {
        return Err("this host has published no key");
    }
    if signed.account != host {
        return Err("the node at this domain says it is another account");
    }
    if signed.domain != domain {
        return Err("the node answered for another domain");
    }
    if nonce.len() != 32 || signed.nonce != nonce {
        return Err("the node did not answer this question");
    }
    if signed.host_nonce.len() != 16 {
        return Err("the node's answer is not one");
    }
    if signed.time_ms.abs_diff(now_ms) > CLOCK_SKEW_MS {
        return Err("the node's answer is not of now");
    }
    if !host_verify(key, &challenge_digest(signed), &answer.signature) {
        return Err("the node at this domain does not hold the key this host published");
    }
    Ok(())
}

/// THE HOST'S CHECK OF A SESSION STATEMENT, but for the nonce (whether it
/// issued it, and has not taken it: its own table says). `me`, `domain`:
/// the account this node is and the domain the request came to.
/// `app_sig_key`: the account's signing key in `session.app`, derived
/// from the roots the chain has for it.
pub fn check_session(request: &SessionRequest, me: &str, domain: &str, chain_id: &[u8; 32], app_sig_key: &[u8; 33], now_ms: u64) -> Result<(), &'static str> {
    let s = &request.session;
    if s.host != me || s.domain != domain {
        return Err("this statement is for another host");
    }
    let (Some(account), Some(app)) = (number_of(&s.account), number_of(&s.app)) else { return Err("not an account and an app") };
    if s.expires_ms <= now_ms {
        return Err("this statement has expired");
    }
    if s.expires_ms - now_ms > MAX_SESSION_MS + CLOCK_SKEW_MS {
        return Err("a session lasts at most an hour");
    }
    let scope = keys::Scope { chain_id: *chain_id, account, app };
    if !keys::verify_for(app_sig_key, &scope, context::SESSION, &session_digest(s), &request.signature) {
        return Err("the statement is not signed by this account's key in this app");
    }
    Ok(())
}

/// THE HOST'S CHECK OF A ROOT UPDATE against the last one it took
/// (`last`: its statement; None: there is none).
pub fn check_root(update: &RootUpdate, last: Option<&Root>, me: &str, domain: &str, account: &str, app: &str, chain_id: &[u8; 32], app_sig_key: &[u8; 33]) -> Result<(), &'static str> {
    let r = &update.root;
    if r.host != me || r.domain != domain {
        return Err("this update is for another host");
    }
    if r.account != account || r.app != app {
        return Err("this update is another account's");
    }
    if !r.root.is_empty() && cid_parts(&r.root).is_none() {
        return Err("the root is not a content id");
    }
    let (sequence, previous) = match last {
        None => (1, [0u8; 32]),
        Some(last) => (last.sequence + 1, root_digest(last)),
    };
    if r.sequence != sequence {
        return Err("not the next update: read the root again");
    }
    if r.previous != previous {
        return Err("this update does not follow the last one: read the root again");
    }
    let (Some(account), Some(app)) = (number_of(account), number_of(app)) else { return Err("not an account and an app") };
    let scope = keys::Scope { chain_id: *chain_id, account, app };
    if !keys::verify_for(app_sig_key, &scope, context::ROOT, &root_digest(r), &update.signature) {
        return Err("the update is not signed by this account's key in this app");
    }
    Ok(())
}

/// THE CLIENT'S CHECK OF WHAT THE HOST ANSWERED TO AN UPDATE: it is the
/// update that was sent, and the host's signature over it is by the key
/// of its row on chain.
pub fn check_ack(ack: &RootAck, sent: &RootUpdate, key: &[u8]) -> Result<(), &'static str> {
    if ack.root != sent.root || ack.signature != sent.signature {
        return Err("the host answered for another update");
    }
    if !host_verify(key, &ack_digest(&ack.root, &ack.signature, ack.host_time_ms, ack.host_bytes), &ack.host_signature) {
        return Err("the host's signature of the update is not by the key it published");
    }
    Ok(())
}

/// THE CLIENT'S CHECK OF A ROOT IT READS BACK (`GET /root`, `/stats`):
/// both signatures, and that it is this account's, in this app, at this
/// host. So neither the host nor anybody between can hand back a root
/// the account never signed.
pub fn check_stored_root(ack: &RootAck, host: &str, domain: &str, account: &str, app: &str, chain_id: &[u8; 32], app_sig_key: &[u8; 33], key: &[u8]) -> Result<(), &'static str> {
    let r = &ack.root;
    if r.host != host || r.domain != domain || r.account != account || r.app != app {
        return Err("the host answered with another account's root");
    }
    let (Some(account), Some(app)) = (number_of(account), number_of(app)) else { return Err("not an account and an app") };
    let scope = keys::Scope { chain_id: *chain_id, account, app };
    if !keys::verify_for(app_sig_key, &scope, context::ROOT, &root_digest(r), &ack.signature) {
        return Err("the root the host answered is not signed by this account");
    }
    if !host_verify(key, &ack_digest(r, &ack.signature, ack.host_time_ms, ack.host_bytes), &ack.host_signature) {
        return Err("the host's signature of the root is not by the key it published");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
