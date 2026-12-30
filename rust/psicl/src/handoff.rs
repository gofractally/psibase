//! Signing in through the browser: the terminal's half of the hand-off.
//!
//! The design page has the whole of it ("Signing in to the terminal client
//! through the browser"). In short: psicl makes a one-time P-256 key pair
//! and a nonce, listens on a port of 127.0.0.1, and shows a link to the
//! supervisor's page with the public key, the port and the nonce in its
//! FRAGMENT, with the name this machine says it has, and a CODE made of
//! those, and of the account the sign-in is for. THE CODE BINDS THE
//! APPROVAL TO THIS TERMINAL: the page works the code out from the key in
//! the link it was opened with and the account typed there, and hands
//! nothing over unless the person TYPES the code this terminal shows. A
//! link that somebody else made carries another key, so its code is
//! another one. The page seals
//! the account's key to the one-time public key (HPKE, RFC 9180, base
//! mode: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-128-GCM) and posts it
//! to the port; or, where it cannot reach the port, shows it as a text
//! for the user to paste into this terminal.
//!
//! Nothing here touches the vault, the node or the screen: this is the
//! sealing, the code, the record and the listener. [`crate::signin`] is
//! the screen and what is done with a record.

use anyhow::{anyhow, bail, Result};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use ring::rand::SecureRandom;
use ring::{aead, hmac};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

/// What every hash and key of this protocol starts from.
/// (The protocol's own text: it stayed as it was when the RECORD became
/// version 3. The link's `v` and the record's `v` say the version.)
pub const LABEL: &[u8] = b"psibase cli-login v2";
pub const VERSION: u32 = 3;
/// The path of the one request the listener answers, and of the page.
pub const PATH: &str = "/cli-login";
pub const PAGE: &str = "/cli-login.html";
/// The code's alphabet: 31 characters, none that looks like another
/// (no 0 or O, no 1, I or L).
pub const ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// The code's length: 12 characters of 31 are 59.4 bits.
pub const CODE_LETTERS: u32 = 12;

// ---------------------------------------------------------------------
// base64url, without padding

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn b64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..=chunk.len() {
            text.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    text
}

pub fn unb64(text: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for ch in text.trim().trim_end_matches('=').bytes() {
        let value = B64
            .iter()
            .position(|b| *b == ch)
            .ok_or_else(|| anyhow!("not base64url"))? as u32;
        acc = acc << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------
// HPKE (RFC 9180), base mode, the suite of the RFC's appendix A.3:
// DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-128-GCM
// (kem_id 0x0010, kdf_id 0x0001, aead_id 0x0001). Written out here over
// P-256, HMAC-SHA-256 and AES-GCM, and held to the RFC's own test vectors
// (A.3.1) by the tests below: conformance, not only agreement with the
// stand-in page.

const KEM_SUITE: &[u8] = b"KEM\x00\x10";
const HPKE_SUITE: &[u8] = b"HPKE\x00\x10\x00\x01\x00\x01";
/// Nk and Nn of AES-128-GCM.
const KEY_LEN: usize = 16;
const NONCE_LEN: usize = 12;

fn extract(salt: &[u8], ikm: &[u8]) -> Vec<u8> {
    let salt = if salt.is_empty() {
        &[0u8; 32][..]
    } else {
        salt
    };
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, salt), ikm)
        .as_ref()
        .to_vec()
}

fn expand(prk: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, prk);
    let (mut out, mut block, mut counter) = (Vec::new(), Vec::new(), 1u8);
    while out.len() < len {
        let mut context = hmac::Context::with_key(&key);
        context.update(&block);
        context.update(info);
        context.update(&[counter]);
        block = context.sign().as_ref().to_vec();
        out.extend_from_slice(&block);
        counter += 1;
    }
    out.truncate(len);
    out
}

fn labeled_extract(suite: &[u8], salt: &[u8], label: &[u8], ikm: &[u8]) -> Vec<u8> {
    extract(salt, &[b"HPKE-v1", suite, label, ikm].concat())
}

fn labeled_expand(suite: &[u8], prk: &[u8], label: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    expand(
        prk,
        &[
            &(len as u16).to_be_bytes()[..],
            b"HPKE-v1",
            suite,
            label,
            info,
        ]
        .concat(),
        len,
    )
}

/// A public key as HPKE and the link write it: the uncompressed point, 65 bytes.
pub fn point(public: &PublicKey) -> Vec<u8> {
    public.to_encoded_point(false).as_bytes().to_vec()
}

/// DeriveKeyPair of DHKEM(P-256) (RFC 9180, 7.1.3): a key pair from input
/// keying material, the same on every implementation. The test vectors
/// are made with it; a sign-in's own keys come from the system's
/// randomness through it.
pub fn derive_key_pair(ikm: &[u8]) -> Result<SecretKey> {
    let prk = labeled_extract(KEM_SUITE, b"", b"dkp_prk", ikm);
    for counter in 0u8..=255 {
        // (The bitmask of P-256 is 0xff: the candidate is taken whole.)
        let candidate = labeled_expand(KEM_SUITE, &prk, b"candidate", &[counter], 32);
        if let Ok(key) = SecretKey::from_slice(&candidate) {
            return Ok(key);
        }
    }
    bail!("no key could be derived")
}

/// The KEM's shared secret (ExtractAndExpand, RFC 9180, 4.1): from the
/// Diffie-Hellman of the ephemeral key and the recipient's, and the two
/// public keys.
fn shared_secret(dh: &[u8], enc: &[u8], recipient: &[u8]) -> Vec<u8> {
    let eae_prk = labeled_extract(KEM_SUITE, b"", b"eae_prk", dh);
    labeled_expand(
        KEM_SUITE,
        &eae_prk,
        b"shared_secret",
        &[enc, recipient].concat(),
        32,
    )
}

/// What KeySchedule gives in base mode (RFC 9180, 5.1).
struct Schedule {
    key: Vec<u8>,
    base_nonce: Vec<u8>,
    // The rest of it, which nothing here uses: kept where the RFC's test
    // vectors are checked.
    #[cfg(test)]
    context: Vec<u8>,
    #[cfg(test)]
    secret: Vec<u8>,
    #[cfg(test)]
    exporter_secret: Vec<u8>,
}

fn key_schedule(shared: &[u8], info: &[u8]) -> Schedule {
    let psk_id_hash = labeled_extract(HPKE_SUITE, b"", b"psk_id_hash", b"");
    let info_hash = labeled_extract(HPKE_SUITE, b"", b"info_hash", info);
    // mode_base = 0x00; the default psk is empty.
    let context = [&[0u8][..], &psk_id_hash, &info_hash].concat();
    let secret = labeled_extract(HPKE_SUITE, shared, b"secret", b"");
    Schedule {
        key: labeled_expand(HPKE_SUITE, &secret, b"key", &context, KEY_LEN),
        base_nonce: labeled_expand(HPKE_SUITE, &secret, b"base_nonce", &context, NONCE_LEN),
        #[cfg(test)]
        exporter_secret: labeled_expand(HPKE_SUITE, &secret, b"exp", &context, 32),
        #[cfg(test)]
        context,
        #[cfg(test)]
        secret,
    }
}

/// The nonce of the message with sequence number `seq`: the base nonce
/// with the number xor-ed into its end (RFC 9180, 5.2).
fn nonce_of(base_nonce: &[u8], seq: u64) -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(base_nonce);
    for (byte, n) in nonce[NONCE_LEN - 8..].iter_mut().zip(seq.to_be_bytes()) {
        *byte ^= n;
    }
    nonce
}

fn aead_key(key: &[u8]) -> Result<aead::LessSafeKey> {
    Ok(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_128_GCM, key).map_err(|_| anyhow!("the sealing key"))?,
    ))
}

fn aead_seal(schedule: &Schedule, seq: u64, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    let mut sealed = plaintext.to_vec();
    aead_key(&schedule.key)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce_of(&schedule.base_nonce, seq)),
            aead::Aad::from(aad),
            &mut sealed,
        )
        .map_err(|_| anyhow!("sealing"))?;
    Ok(sealed)
}

fn aead_open(schedule: &Schedule, seq: u64, aad: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
    let mut buffer = ciphertext.to_vec();
    let plain = aead_key(&schedule.key)?
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce_of(&schedule.base_nonce, seq)),
            aead::Aad::from(aad),
            &mut buffer,
        )
        .map_err(|_| anyhow!("it does not open with this terminal's one-time key"))?;
    Ok(plain.to_vec())
}

/// The sender's side of the KEM and the key schedule (SetupBaseS): the
/// encapsulated key and the schedule.
fn setup_sender(recipient: &PublicKey, info: &[u8], ephemeral: &SecretKey) -> (Vec<u8>, Schedule) {
    let enc = point(&ephemeral.public_key());
    let dh = p256::ecdh::diffie_hellman(ephemeral.to_nonzero_scalar(), recipient.as_affine());
    let shared = shared_secret(dh.raw_secret_bytes(), &enc, &point(recipient));
    (enc, key_schedule(&shared, info))
}

/// The recipient's side (SetupBaseR).
fn setup_recipient(recipient: &SecretKey, info: &[u8], enc: &[u8]) -> Result<Schedule> {
    let ephemeral = PublicKey::from_sec1_bytes(enc).map_err(|_| anyhow!("not a sealed record"))?;
    let dh = p256::ecdh::diffie_hellman(recipient.to_nonzero_scalar(), ephemeral.as_affine());
    Ok(key_schedule(
        &shared_secret(dh.raw_secret_bytes(), enc, &point(&recipient.public_key())),
        info,
    ))
}

/// Seals `plaintext` to `recipient` (what the PAGE does; here for tests,
/// the test vector and the stand-in). The sealed bytes are the ephemeral
/// public key (65 bytes) followed by the ciphertext and its 16-byte tag;
/// one message per key (sequence number 0), no associated data.
pub fn seal(
    recipient: &PublicKey,
    info: &[u8],
    plaintext: &[u8],
    ephemeral: &SecretKey,
) -> Result<Vec<u8>> {
    let (enc, schedule) = setup_sender(recipient, info, ephemeral);
    Ok([enc, aead_seal(&schedule, 0, b"", plaintext)?].concat())
}

/// Opens what was sealed to `recipient`'s public key with the same `info`.
pub fn open(recipient: &SecretKey, info: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < 65 + 16 {
        bail!("too short to be a sealed record");
    }
    let (enc, ciphertext) = sealed.split_at(65);
    aead_open(&setup_recipient(recipient, info, enc)?, 0, b"", ciphertext)
}

// ---------------------------------------------------------------------
// One sign-in: the one-time key, the nonce, the link, the code

/// What the page seals: JSON, UTF-8, these members and no others needed.
/// `privateKey` is the account's key as text: WIF for secp256k1 (what a
/// passkey account has), or a PKCS #8 PEM document. `expires` is seconds
/// since 1970. `secret`: P, THE VAULT SECRET FROM THE PASSKEY (32 bytes,
/// hex), which the page has because the passkey was just used there.
/// Everything a terminal's vault does for the account beyond signing
/// its transactions comes from it, made in the vault process as the
/// browser's vault makes it (`psibase_vault::roots`,
/// `psibase_vault::sealing`): the account's key roots and app-keys
/// master (what opens what is sealed to the account), and each app's
/// sealing key (an app's settings and data in the account's files). It
/// is also what the account's vault wallets come from. INTO THE VAULT
/// PROCESS'S MEMORY AND NOWHERE ELSE: never written to a file, never
/// answered by any operation, gone when the vault process ends or the
/// terminal is signed out.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub v: u32,
    pub chain: String,
    pub account: String,
    pub key_type: String,
    pub private_key: String,
    pub expires: u64,
    /// Never absent: there is no hand-off of the signing key alone.
    pub secret: String,
}

/// What a `String` held is overwritten in place (same length), for a text
/// that was a private key.
pub fn wipe(text: &mut String) {
    unsafe { text.as_bytes_mut() }.fill(b'0');
}

/// A text that is wiped when it is dropped. Never printed.
pub struct Wiped(String);

impl Wiped {
    pub fn of(text: String) -> Wiped {
        Wiped(text)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Drop for Wiped {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// A record is private keys: what it held is overwritten when it goes.
impl Drop for Record {
    fn drop(&mut self) {
        self.wipe_keys();
    }
}

impl Record {
    /// Overwrites every private key the record holds.
    pub fn wipe_keys(&mut self) {
        for text in [&mut self.private_key, &mut self.secret] {
            wipe(text);
        }
    }
}

impl Record {
    /// The secret as the vault takes it (`psibase_vault::roots::Handed`,
    /// JSON): with the network and the account's number it is of.
    /// (Written out by hand: no tree of values holds a copy of it, and the text is wiped when dropped.)
    pub fn roots_for_the_vault(&self) -> Result<Wiped> {
        let account = psibase::AccountNumber::from_exact(&self.account)
            .map_err(|_| anyhow!("The response names no account."))?
            .value;
        let hex = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex(&self.chain) || !hex(&self.secret) {
            bail!("The response's vault secret is not one. Nothing was signed in.");
        }
        Ok(Wiped(format!(
            r#"{{"chain":"{}","account":"{account}","secret":"{}"}}"#,
            self.chain.to_ascii_lowercase(),
            self.secret.to_ascii_lowercase()
        )))
    }
}

/// A record is never printed: it is two kinds of private key.
impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Record {{ v: {}, chain: {}, account: {}, keyType: {}, expires: {} }}",
            self.v, self.chain, self.account, self.key_type, self.expires
        )
    }
}

pub struct Offer {
    pub secret: SecretKey,
    /// 16 bytes.
    pub nonce: Vec<u8>,
    pub port: u16,
    /// The name this machine says it has ([`machine`]): shown by the
    /// page as the terminal's own word.
    pub machine: String,
    /// THE ACCOUNT THIS SIGN-IN IS FOR, asked for in the terminal before
    /// the link is shown: part of the code, and the one account a record
    /// is taken for.
    pub account: String,
}

/// A machine's name as the link carries it: 1 to 63 of letters, digits,
/// `.` and `-`; anything else in it is written `-`, and a machine that
/// says no name is `unnamed`.
pub fn machine_name(raw: &[u8]) -> String {
    let name: String = raw
        .iter()
        .take(63)
        .map(|b| {
            if b.is_ascii_alphanumeric() || *b == b'.' || *b == b'-' {
                *b as char
            } else {
                '-'
            }
        })
        .collect();
    if name.is_empty() {
        "unnamed".to_string()
    } else {
        name
    }
}

/// What this machine says its name is (`gethostname`).
pub fn machine() -> String {
    let mut buffer = [0u8; 256];
    let named = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len() - 1) } == 0;
    let end = buffer.iter().position(|b| *b == 0).unwrap_or(0);
    machine_name(if named { &buffer[..end] } else { b"" })
}

/// NO CORE FILE of this process: it holds, or is about to hold, an
/// account's keys in its memory, and a core file would be those keys on
/// a disk. (What the system may write of memory to swap is not covered.)
pub fn no_core_file() -> Result<()> {
    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } != 0 {
        bail!(
            "this process could not be kept from writing a core file: {}",
            std::io::Error::last_os_error()
        );
    }
    #[cfg(target_os = "linux")]
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) } != 0 {
        bail!(
            "this process could not be made undumpable: {}",
            std::io::Error::last_os_error()
        );
    }
    Ok(())
}

/// The largest core file this process may write, in bytes.
#[cfg(test)]
pub fn core_file_limit() -> u64 {
    let mut limit = libc::rlimit {
        rlim_cur: 1,
        rlim_max: 1,
    };
    unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) };
    limit.rlim_cur as u64
}

pub fn random(len: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow!("no randomness"))?;
    Ok(bytes)
}

/// A GIVEN one-time key, for tests of the sign-in only: its 32 bytes in
/// base64url, as the nonce given beside it is written.
pub fn given_secret(text: &str) -> Result<SecretKey> {
    let bytes = unb64(text)?;
    if bytes.len() != 32 {
        bail!("a one-time key is 32 bytes in base64url");
    }
    SecretKey::from_slice(&bytes).map_err(|_| anyhow!("not a P-256 key"))
}

impl Offer {
    pub fn new(port: u16, account: &str) -> Result<Offer> {
        let secret = loop {
            if let Ok(secret) = SecretKey::from_slice(&random(32)?) {
                break secret;
            }
        };
        Ok(Offer {
            secret,
            nonce: random(16)?,
            port,
            machine: machine(),
            account: account.to_string(),
        })
    }

    pub fn public(&self) -> Vec<u8> {
        point(&self.secret.public_key())
    }

    /// `info` of the sealing: a record sealed for another sign-in (another
    /// nonce) does not open.
    pub fn info(&self) -> Vec<u8> {
        [LABEL, &self.nonce].concat()
    }

    /// Everything the page needs is in the fragment, which reaches no
    /// server and no log.
    pub fn link(&self, root_host: &str) -> String {
        format!(
            "https://supervisor.{root_host}{PAGE}#v={VERSION}&k={}&p={}&n={}&m={}",
            b64(&self.public()),
            self.port,
            b64(&self.nonce),
            self.machine
        )
    }

    /// THE CODE of this sign-in: of this terminal's one-time key and the
    /// rest of its link, and of the account. The page hands nothing over
    /// unless it is typed there. No secret: whoever has the link and the
    /// account's name can work it out; what it does is tell THIS
    /// terminal's link from one that somebody else made.
    pub fn code(&self) -> String {
        code(
            &self.public(),
            &self.nonce,
            self.port,
            &self.machine,
            &self.account,
        )
    }

    /// Opens a sealed record (base64url, as posted or pasted) and reads it.
    pub fn open(&self, sealed: &str) -> Result<Record> {
        let sealed = unb64(sealed)
            .map_err(|_| anyhow!("what arrived is not a response of the sign-in page"))?;
        let mut plain = open(&self.secret, &self.info(), &sealed)
            .map_err(|_| anyhow!("what arrived was not made for this sign-in: it does not open with this terminal's one-time key"))?;
        let record = read(&plain);
        // (The record's text is private keys: it does not outlive the reading.)
        plain.fill(0);
        record
    }
}

/// A record from its text. A record of another version is said to be
/// one, in words, before anything else of it is read.
pub(crate) fn read(plain: &[u8]) -> Result<Record> {
    #[derive(serde::Deserialize)]
    struct Versioned {
        v: u32,
    }
    if let Ok(Versioned { v }) = serde_json::from_slice::<Versioned>(plain) {
        if v != VERSION {
            bail!("The sign-in page and this psicl are of different versions: the page speaks version {v} of the sign-in, this psicl version {VERSION}. Update the older one. Nothing was signed in");
        }
    }
    serde_json::from_slice(plain)
        .map_err(|_| anyhow!("what arrived opens, and is not a sign-in record"))
}

/// SHA-256(LABEL || public key (65 bytes) || nonce (16 bytes) || port
/// (2 bytes, big-endian) || the machine's name (its length, one byte,
/// then its bytes) || the account's name (the same way)); its first 8
/// bytes as a number (big-endian), modulo 31^12, written in base 31 with
/// [`ALPHABET`], most significant first: 12 characters in three groups
/// of four. (59.4 bits: a link with another key and the same code takes
/// about 2^59 tries to make.)
pub fn code(public: &[u8], nonce: &[u8], port: u16, machine: &str, account: &str) -> String {
    let named = |name: &str| [&[name.len() as u8][..], name.as_bytes()].concat();
    let digest = Sha256::digest(
        [
            LABEL,
            public,
            nonce,
            &port.to_be_bytes()[..],
            &named(machine),
            &named(account),
        ]
        .concat(),
    );
    let base = ALPHABET.len() as u64;
    let mut number = u64::from_be_bytes(digest[..8].try_into().unwrap()) % base.pow(CODE_LETTERS);
    let mut text = vec![0u8; CODE_LETTERS as usize];
    for letter in text.iter_mut().rev() {
        *letter = ALPHABET[(number % base) as usize];
        number /= base;
    }
    let text = String::from_utf8(text).unwrap();
    format!("{}-{}-{}", &text[..4], &text[4..8], &text[8..])
}

/// What is wrong with a record, before the node is asked whether the key
/// is the account's: in words, or nothing.
pub fn check(record: &Record, chain: &str, now_seconds: u64, account: &str) -> Result<()> {
    if record.v != VERSION {
        bail!("The sign-in page and this psicl are of different versions: the page speaks version {} of the sign-in, this psicl version {VERSION}. Update the older one. Nothing was signed in.", record.v);
    }
    // THE ACCOUNT THE SIGN-IN WAS STARTED FOR, and no other: its name is part of the code that was typed.
    if record.account != account {
        bail!("The response is for the account {}, and this sign-in was started for {account}. Nothing was signed in.", if psibase::AccountNumber::from_exact(&record.account).is_ok() { record.account.as_str() } else { "(no account)" });
    }
    if record.expires <= now_seconds {
        bail!("The response had expired before it arrived. Start the sign-in again.");
    }
    if !chain.is_empty() && !record.chain.eq_ignore_ascii_case(chain) {
        bail!("The response is for another network than the one this terminal is connected to. Nothing was signed in.");
    }
    // (A NAME: the text of a number, `#...`, is the name of no account.)
    if record.account.parse::<psibase::AccountName>().is_err() {
        bail!("The response names no account.");
    }
    Ok(())
}

// ---------------------------------------------------------------------
// The listener: 127.0.0.1 only, one request that counts

/// A sealed record that was posted with the right nonce, and where to say
/// what became of it: the page in the browser's tab is written from that.
pub struct Delivery {
    pub sealed: String,
    /// `Ok((account, network))`, or why not.
    pub verdict: mpsc::Sender<Verdict>,
    /// The listener's thread says here that the tab was answered: the
    /// page that tells the verdict is written ([`answered_within`]).
    pub answered: mpsc::Receiver<()>,
}

/// The terminal's verdict on a delivery: `Ok((account, network))`, or why
/// it signed nobody in.
pub type Verdict = std::result::Result<(String, String), String>;

pub struct Listener {
    pub port: u16,
    stop: Stopper,
}

/// WHAT STOPS A LISTENER: one end of a pair of sockets. The listener's
/// thread waits on the other end together with its port
/// ([`knock_or_stop`]), and IS WOKEN when this end is shut or dropped.
/// There is no flag the thread would have to look at from time to time.
struct Stopper(UnixStream);

impl Stopper {
    /// The stopper, and the end a listener's thread waits on.
    fn pair() -> Result<(Stopper, UnixStream)> {
        let (mine, theirs) = UnixStream::pair()?;
        Ok((Stopper(mine), theirs))
    }

    fn stop(&self) {
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}

/// What ended the wait of a listener's thread.
#[derive(Debug, PartialEq, Eq)]
enum Woke {
    /// The listener was stopped, or dropped.
    Stop,
    /// Somebody connected to the port.
    Knock,
}

/// The wait of a listener's thread has no time limit (`poll`'s word for it).
const NO_LIMIT: libc::c_int = -1;

/// A LISTENER'S THREAD WAITS HERE for as long as nobody connects to `door`
/// and the listener is not stopped (`stopped`: the thread's end of the
/// [`Stopper`]'s pair). THE WAIT HAS NO TIME LIMIT and looks at nothing in
/// between: the thread does not run again until one of the two happened.
/// Where both did, the stop counts.
fn knock_or_stop(door: &impl AsRawFd, stopped: &impl AsRawFd) -> Woke {
    let waited_for = |fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let mut fds = [
        waited_for(stopped.as_raw_fd()),
        waited_for(door.as_raw_fd()),
    ];
    loop {
        // SAFETY: two entries, each an open descriptor the caller holds for the whole call.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, NO_LIMIT) };
        let interrupted =
            || std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted;
        match ready {
            // (A signal came: the wait goes on.)
            n if n < 0 && interrupted() => continue,
            // The wait could not be made, or ended with nothing to say (it has no time limit, so that
            // cannot be): the listener is over, rather than a thread that turns in a loop.
            n if n <= 0 => return Woke::Stop,
            _ if fds[0].revents != 0 => return Woke::Stop,
            _ => return Woke::Knock,
        }
    }
}

/// How long the browser's tab is kept waiting for the terminal's verdict.
const VERDICT_WAIT: Duration = Duration::from_secs(60);

/// THE BROWSER'S TAB WAITS FOR THE TERMINAL'S VERDICT, at most `limit`:
/// the listener's thread blocks in the receive until the verdict is
/// there, the terminal dropped the delivery, or the time is over. None:
/// there is no verdict.
fn verdict_within(answer: &mpsc::Receiver<Verdict>, limit: Duration) -> Option<Verdict> {
    answer.recv_timeout(limit).ok()
}

/// How long a terminal that signed in waits for the listener's thread to
/// say that the tab was answered, before its session ends.
pub const ANSWERED_WAIT: Duration = Duration::from_secs(1);

/// THE TAB IS ANSWERED, on the listener's thread: the terminal's verdict
/// is waited for (`answer`, at most `limit`), the page that tells it is
/// written, AND ONLY THEN the thread says so (`said`). A terminal that
/// signed in waits for that word before its session ends
/// ([`answered_within`]): it does not pause for a time in which the page
/// was probably written.
fn answer_tab(
    tab: &mut impl Write,
    answer: &mpsc::Receiver<Verdict>,
    limit: Duration,
    said: &mpsc::Sender<()>,
) {
    match verdict_within(answer, limit) {
        Some(Ok((account, network))) => respond(
            tab,
            "200 OK",
            &html(
                "Signed in",
                &format!(
                    "The terminal is signed in as {account} on {network}. You can close this tab."
                ),
            ),
        ),
        _ => respond(tab, "200 OK", &html("Not signed in", FAILED_PAGE)),
    }
    // (Where nobody waits for the word any more, it is said to nobody.)
    let _ = said.send(());
}

/// THE TERMINAL WAITS FOR THE LISTENER'S THREAD TO SAY THAT THE TAB WAS
/// ANSWERED, at most `limit`: it blocks in the receive until the thread
/// said so, the thread is gone without a word, or the time is over.
/// `true`: the thread said so.
pub fn answered_within(answered: &mpsc::Receiver<()>, limit: Duration) -> bool {
    answered.recv_timeout(limit).is_ok()
}

#[cfg(test)]
impl Delivery {
    /// For tests: a delivery nobody posted, with the ends a listener's
    /// thread holds of it: where the terminal's verdict comes out, and
    /// where that thread says that the tab was answered.
    pub(crate) fn of_a_test(sealed: &str) -> (Delivery, mpsc::Receiver<Verdict>, mpsc::Sender<()>) {
        let (verdict, answer) = mpsc::channel();
        let (said, answered) = mpsc::channel();
        let sealed = sealed.to_string();
        (
            Delivery {
                sealed,
                verdict,
                answered,
            },
            answer,
            said,
        )
    }

    /// For tests: a delivery whose tab is `tab`, which a thread of its
    /// own answers with the code a listener's thread answers its tab
    /// with ([`answer_tab`]). No port is opened.
    pub(crate) fn with_a_tab(tab: impl Write + Send + 'static) -> Delivery {
        let (delivery, answer, said) = Delivery::of_a_test("");
        std::thread::spawn(move || {
            let mut tab = tab;
            answer_tab(&mut tab, &answer, VERDICT_WAIT, &said)
        });
        delivery
    }
}

/// For tests: a browser's tab that is no socket. What is written to it
/// is kept, and NOTHING IS WRITTEN before the test lets it through: the
/// first write is held until the gate's other end is sent to or dropped.
#[cfg(test)]
pub(crate) struct HeldTab {
    pub written: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    gate: Option<mpsc::Receiver<()>>,
}

#[cfg(test)]
impl HeldTab {
    /// The tab, what is written to it, and what lets the writing through.
    pub(crate) fn new() -> (
        HeldTab,
        std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        mpsc::Sender<()>,
    ) {
        let written = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (open, gate) = mpsc::channel();
        let tab = HeldTab {
            written: written.clone(),
            gate: Some(gate),
        };
        (tab, written, open)
    }
}

#[cfg(test)]
impl Write for HeldTab {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if let Some(gate) = self.gate.take() {
            let _ = gate.recv();
        }
        self.written.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The page the browser's new tab shows. It is whole in itself: no script, no
/// file fetched, and the reply's policy allows nothing but its own style.
fn html(title: &str, text: &str) -> String {
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let good = title == "Signed in";
    let mark = if good {
        "<path d=\"M7 12.5l3.2 3.2L17 9\"/>"
    } else {
        "<path d=\"M12 7v6\"/><path d=\"M12 16.5v.5\"/>"
    };
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"color-scheme\" content=\"light dark\"><title>{title} · psibase</title><style>\
         :root{{--bg:#f6f7f9;--card:#fff;--ink:#16181d;--soft:#5b6270;--line:#e3e6eb;--mark:{light}}}\
         @media(prefers-color-scheme:dark){{:root{{--bg:#0f1115;--card:#181b21;--ink:#eceef2;--soft:#9aa3b2;--line:#272b33;--mark:{dark}}}}}\
         *{{box-sizing:border-box}}\
         body{{margin:0;min-height:100vh;display:grid;place-items:center;padding:24px;background:var(--bg);color:var(--ink);\
         font:16px/1.5 system-ui,-apple-system,\"Segoe UI\",sans-serif}}\
         main{{width:100%;max-width:26rem;padding:40px 32px 28px;text-align:center;background:var(--card);\
         border:1px solid var(--line);border-radius:16px;box-shadow:0 8px 30px rgba(0,0,0,.06)}}\
         svg{{width:56px;height:56px;fill:none;stroke:var(--mark);stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}}\
         h1{{margin:16px 0 8px;font-size:1.5rem;font-weight:650;letter-spacing:-.01em}}\
         p{{margin:0;color:var(--soft)}}\
         footer{{margin-top:28px;padding-top:16px;border-top:1px solid var(--line);font-size:.8rem;color:var(--soft)}}\
         code{{font:inherit;font-family:ui-monospace,SFMono-Regular,Menlo,monospace}}\
         </style></head><body><main>\
         <svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"10\"/>{mark}</svg>\
         <h1>{title}</h1><p>{text}</p>\
         <footer>This page came from <code>psicl</code>, running in your terminal on this computer.</footer>\
         </main></body></html>",
        title = escape(title),
        text = escape(text),
        light = if good { "#1a8f5c" } else { "#c2410c" },
        dark = if good { "#4cc38a" } else { "#fb923c" },
    )
}

fn respond(stream: &mut impl Write, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

pub const FAILED_PAGE: &str =
    "This did not sign the terminal in. Look at the terminal: it says why, and what to do.";

/// One request: `Some((b, n))` if it is the POST of the form to [`PATH`].
fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let (head_end, length) = loop {
        let n = stream.read(&mut buffer).ok()?;
        if n == 0 || data.len() > 64 * 1024 {
            return None;
        }
        data.extend_from_slice(&buffer[..n]);
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..at]).to_string();
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (at + 4, length.min(64 * 1024));
        }
    };
    while data.len() < head_end + length {
        let n = stream.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buffer[..n]);
    }
    let head = String::from_utf8_lossy(&data[..head_end]).to_string();
    let mut first = head.lines().next()?.split_whitespace();
    if (first.next()?, first.next()?) != ("POST", PATH) {
        return None;
    }
    let body = String::from_utf8_lossy(&data[head_end..]).to_string();
    let field = |name: &str| {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.replace("%3D", "").replace("%3d", ""))
    };
    Some((field("b")?, field("n")?))
}

/// The developer's lines for a hand-off that arrived (see `start_saying`).
const HANDOFF_RECEIVED: &str = "sign-in: hand-off received; its nonce matched";
const HANDOFF_REFUSED: &str =
    "sign-in: hand-off received; its nonce did not match, and it was refused";

impl Listener {
    /// Listens on 127.0.0.1 (never another address) on `port` (0: one the
    /// system picks, which is above 1023). It answers `POST /cli-login`
    /// and nothing else; a POST with another nonce is refused and does not
    /// count; the first with the right nonce is handed out, and when its
    /// verdict is in the listener is done, whatever the verdict.
    ///
    /// `hand`: WHERE THE DELIVERY GOES. It is called on the listener's own
    /// thread with the one delivery that counts, and passes it to whoever
    /// waits for it (a terminal's loop, on a channel that loop waits on:
    /// nobody has to look for a delivery from time to time). `false`:
    /// nobody takes it any more, and the tab is told so.
    pub fn start(
        port: u16,
        nonce: &[u8],
        hand: impl FnMut(Delivery) -> bool + Send + 'static,
    ) -> Result<Listener> {
        Self::start_saying(port, nonce, hand, crate::dev_log)
    }

    /// A listener that listens nowhere, for a test of a screen that
    /// holds one: no port is opened and no thread runs.
    #[cfg(test)]
    pub(crate) fn of_a_test() -> Listener {
        let (stop, _) = Stopper::pair().unwrap();
        Listener { port: 0, stop }
    }

    /// `start`, with where the developer's lines go: one line for each
    /// hand-off that arrives, which says whether its nonce was this
    /// sign-in's and NOTHING of what was handed over.
    fn start_saying(
        port: u16,
        nonce: &[u8],
        mut hand: impl FnMut(Delivery) -> bool + Send + 'static,
        say: impl Fn(&str) + Send + 'static,
    ) -> Result<Listener> {
        let listener =
            TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).map_err(|error| {
                anyhow!("This terminal could not listen on 127.0.0.1 for the browser ({error}).")
            })?;
        let port = listener.local_addr()?.port();
        if port < 1024 {
            bail!("This terminal could not listen on a port the sign-in page accepts (1024 to 65535).");
        }
        // (Not to wait in `accept`: the thread waits in `knock_or_stop`, for the port and the stopper at once.)
        listener.set_nonblocking(true)?;
        let nonce = b64(nonce);
        let (stop, stopped) = Stopper::pair()?;
        std::thread::spawn(move || loop {
            // THE THREAD WAITS HERE, with no time limit. Dropped or told to stop: the port is closed.
            if knock_or_stop(&listener, &stopped) == Woke::Stop {
                return;
            }
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                // Whoever knocked is gone again: the wait goes on.
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
                // The system could not hand the connection out (no descriptor left, say), and may say
                // so again at once: then not in a spin.
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };
            let _ = stream.set_nonblocking(false);
            let Some((sealed, n)) = read_request(&mut stream) else {
                respond(
                    &mut stream,
                    "404 Not Found",
                    &html("Not found", "Nothing is here."),
                );
                continue;
            };
            if n != nonce {
                say(HANDOFF_REFUSED);
                respond(
                    &mut stream,
                    "403 Forbidden",
                    &html("Not signed in", FAILED_PAGE),
                );
                continue;
            }
            say(HANDOFF_RECEIVED);
            let (verdict, answer) = mpsc::channel();
            let (said, answered) = mpsc::channel();
            let delivery = Delivery {
                sealed,
                verdict,
                answered,
            };
            if !hand(delivery) {
                respond(&mut stream, "410 Gone", &html("Not signed in", FAILED_PAGE));
                return;
            }
            // The terminal opens it, checks it and asks the node; the tab
            // waits for that, and the terminal is told when its page is
            // written.
            answer_tab(&mut stream, &answer, VERDICT_WAIT, &said);
            // One delivery: the port is closed with the listener.
            return;
        });
        Ok(Listener { port, stop })
    }

    /// Stops listening (a paste came first; the user gave up): the
    /// listener's thread is woken, and closes the port.
    pub fn stop(&self) {
        self.stop.stop();
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn vector() -> (Offer, SecretKey, Record) {
        let offer = Offer {
            secret: SecretKey::from_slice(&[0x11; 32]).unwrap(),
            nonce: (0u8..16).collect(),
            port: 49152,
            machine: "laptop.local".into(),
            account: "alice".into(),
        };
        let ephemeral = SecretKey::from_slice(&[0x22; 32]).unwrap();
        let record = Record {
            v: 3,
            chain: "c0ffee".into(),
            account: "alice".into(),
            key_type: "secp256k1".into(),
            private_key: "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn".into(),
            expires: 2_000_000_000,
            secret: "dd".repeat(32),
        };
        (offer, ephemeral, record)
    }

    #[test]
    fn a_given_one_time_key_is_its_32_bytes_in_base64url() {
        let key = given_secret(&b64(&[0x11; 32])).unwrap();
        assert_eq!(key.to_bytes().as_slice(), &[0x11; 32]);
        // The same bytes as 64 hex digits: no key is given so.
        assert!(given_secret(&"11".repeat(32)).is_err());
        // One byte short: nothing is put in its place.
        assert!(given_secret(&b64(&[0x11; 31])).is_err());
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 9180, Appendix A.3.1 ("DHKEM(P-256, HKDF-SHA256), HKDF-SHA256,
    /// AES-128-GCM", "Base Setup Information"), A.3.1.1 ("Encryptions")
    /// and A.3.1.2 ("Exported Values"): the numbers as the published text
    /// has them (https://www.rfc-editor.org/rfc/rfc9180.txt). Every step
    /// of the hand-written HPKE is held to them: DeriveKeyPair, Encap and
    /// Decap with the shared secret, the key schedule, the encryptions
    /// with their sequence numbers and associated data, and the exporter.
    #[test]
    fn hpke_is_rfc_9180s_by_its_appendix_a_3_1() {
        // A.3.1: mode 0, kem_id 16, kdf_id 1, aead_id 1.
        assert_eq!(
            (KEM_SUITE, HPKE_SUITE),
            (&b"KEM\x00\x10"[..], &b"HPKE\x00\x10\x00\x01\x00\x01"[..])
        );
        let info = unhex("4f6465206f6e2061204772656369616e2055726e");
        // DeriveKeyPair(ikmE), DeriveKeyPair(ikmR).
        let ephemeral = derive_key_pair(&unhex(
            "4270e54ffd08d79d5928020af4686d8f6b7d35dbe470265f1f5aa22816ce860e",
        ))
        .unwrap();
        assert_eq!(
            hex(&ephemeral.to_bytes()),
            "4995788ef4b9d6132b249ce59a77281493eb39af373d236a1fe415cb0c2d7beb",
            "skEm"
        );
        let pk_e = "04a92719c6195d5085104f469a8b9814d5838ff72b60501e2c4466e5e67b325ac98536d7b61a1af4b78e5b7f951c0900be863c403ce65c9bfcb9382657222d18c4";
        assert_eq!(hex(&point(&ephemeral.public_key())), pk_e, "pkEm");
        let recipient = derive_key_pair(&unhex(
            "668b37171f1072f3cf12ea8a236a45df23fc13b82af3609ad1e354f6ef817550",
        ))
        .unwrap();
        assert_eq!(
            hex(&recipient.to_bytes()),
            "f3ce7fdae57e1a310d87f1ebbde6f328be0a99cdbcadf4d6589cf29de4b8ffd2",
            "skRm"
        );
        assert_eq!(
            hex(&point(&recipient.public_key())),
            "04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f706a826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0",
            "pkRm"
        );
        // Encap: enc and the shared secret; Decap gives the same.
        let enc = point(&ephemeral.public_key());
        assert_eq!(hex(&enc), pk_e, "enc");
        let shared_hex = "c0d26aeab536609a572b07695d933b589dcf363ff9d93c93adea537aeabb8cb8";
        let dh_s = p256::ecdh::diffie_hellman(
            ephemeral.to_nonzero_scalar(),
            recipient.public_key().as_affine(),
        );
        let shared = shared_secret(
            dh_s.raw_secret_bytes(),
            &enc,
            &point(&recipient.public_key()),
        );
        assert_eq!(hex(&shared), shared_hex, "shared_secret (Encap)");
        let dh_r = p256::ecdh::diffie_hellman(
            recipient.to_nonzero_scalar(),
            ephemeral.public_key().as_affine(),
        );
        assert_eq!(
            hex(&shared_secret(
                dh_r.raw_secret_bytes(),
                &enc,
                &point(&recipient.public_key())
            )),
            shared_hex,
            "shared_secret (Decap)"
        );
        // The key schedule.
        let (sent_enc, sender) = setup_sender(&recipient.public_key(), &info, &ephemeral);
        assert_eq!(sent_enc, enc);
        assert_eq!(
            hex(&sender.context),
            "00b88d4e6d91759e65e87c470e8b9141113e9ad5f0c8ceefc1e088c82e6980500798e486f9c9c09c9b5c753ac72d6005de254c607d1b534ed11d493ae1c1d9ac85",
            "key_schedule_context"
        );
        assert_eq!(
            hex(&sender.secret),
            "2eb7b6bf138f6b5aff857414a058a3f1750054a9ba1f72c2cf0684a6f20b10e1",
            "secret"
        );
        assert_eq!(hex(&sender.key), "868c066ef58aae6dc589b6cfdd18f97e", "key");
        assert_eq!(
            hex(&sender.base_nonce),
            "4e0bc5018beba4bf004cca59",
            "base_nonce"
        );
        assert_eq!(
            hex(&sender.exporter_secret),
            "14ad94af484a7ad3ef40e9f3be99ecc6fa9036df9d4920548424df127ee0d99f",
            "exporter_secret"
        );
        let receiver = setup_recipient(&recipient, &info, &enc).unwrap();
        assert_eq!(
            (
                &receiver.key,
                &receiver.base_nonce,
                &receiver.exporter_secret
            ),
            (&sender.key, &sender.base_nonce, &sender.exporter_secret)
        );
        // A.3.1.1: the encryptions: (sequence number, aad, nonce, ct). The
        // plaintext is the same in each.
        let pt = unhex("4265617574792069732074727574682c20747275746820626561757479");
        let encryptions = [
            (0u64, "436f756e742d30", "4e0bc5018beba4bf004cca59", "5ad590bb8baa577f8619db35a36311226a896e7342a6d836d8b7bcd2f20b6c7f9076ac232e3ab2523f39513434"),
            (1, "436f756e742d31", "4e0bc5018beba4bf004cca58", "fa6f037b47fc21826b610172ca9637e82d6e5801eb31cbd3748271affd4ecb06646e0329cbdf3c3cd655b28e82"),
            (2, "436f756e742d32", "4e0bc5018beba4bf004cca5b", "895cabfac50ce6c6eb02ffe6c048bf53b7f7be9a91fc559402cbc5b8dcaeb52b2ccc93e466c28fb55fed7a7fec"),
            (4, "436f756e742d34", "4e0bc5018beba4bf004cca5d", "8787491ee8df99bc99a246c4b3216d3d57ab5076e18fa27133f520703bc70ec999dd36ce042e44f0c3169a6a8f"),
            (255, "436f756e742d323535", "4e0bc5018beba4bf004ccaa6", "2ad71c85bf3f45c6eca301426289854b31448bcf8a8ccb1deef3ebd87f60848aa53c538c30a4dac71d619ee2cd"),
            (256, "436f756e742d323536", "4e0bc5018beba4bf004ccb59", "10f179686aa2caec1758c8e554513f16472bd0a11e2a907dde0b212cbe87d74f367f8ffe5e41cd3e9962a6afb2"),
        ];
        for (seq, aad, nonce, ct) in encryptions {
            assert_eq!(
                hex(&nonce_of(&sender.base_nonce, seq)),
                nonce,
                "the nonce of sequence number {seq}"
            );
            assert_eq!(
                hex(&aead_seal(&sender, seq, &unhex(aad), &pt).unwrap()),
                ct,
                "the ciphertext of sequence number {seq}"
            );
            assert_eq!(
                aead_open(&receiver, seq, &unhex(aad), &unhex(ct)).unwrap(),
                pt,
                "opening sequence number {seq}"
            );
            // Another sequence number, or other associated data, does not open it.
            assert!(aead_open(&receiver, seq + 1, &unhex(aad), &unhex(ct)).is_err());
            assert!(aead_open(&receiver, seq, b"Count-x", &unhex(ct)).is_err());
        }
        // A.3.1.2: the exported values (L = 32): Export(exporter_context, L)
        // = LabeledExpand(exporter_secret, "sec", exporter_context, L).
        let exports = [
            (
                "",
                "5e9bc3d236e1911d95e65b576a8a86d478fb827e8bdfe77b741b289890490d4d",
            ),
            (
                "00",
                "6cff87658931bda83dc857e6353efe4987a201b849658d9b047aab4cf216e796",
            ),
            (
                "54657374436f6e74657874",
                "d8f1ea7942adbba7412c6d431c62d01371ea476b823eb697e1f6e6cae1dab85a",
            ),
        ];
        for (context, value) in exports {
            assert_eq!(
                hex(&labeled_expand(
                    HPKE_SUITE,
                    &sender.exporter_secret,
                    b"sec",
                    &unhex(context),
                    32
                )),
                value,
                "exported value for {context:?}"
            );
        }
        // And the two calls a sign-in uses are those steps: sealed with no
        // associated data at sequence number 0, the encapsulated key first.
        let sealed = seal(&recipient.public_key(), &info, &pt, &ephemeral).unwrap();
        assert_eq!(&sealed[..65], &enc[..]);
        assert_eq!(sealed[65..], aead_seal(&sender, 0, b"", &pt).unwrap()[..]);
        assert_eq!(open(&recipient, &info, &sealed).unwrap(), pt);
    }

    /// The vector of the design page: `cargo test -p psicl vector -- --nocapture` prints it.
    #[test]
    fn the_test_vector_of_the_specification() {
        let (offer, ephemeral, record) = vector();
        let plaintext = serde_json::to_vec(&record).unwrap();
        let sealed = seal(
            &offer.secret.public_key(),
            &offer.info(),
            &plaintext,
            &ephemeral,
        )
        .unwrap();
        println!("recipient private key  {}", hex(&offer.secret.to_bytes()));
        println!("recipient public key   {}", hex(&offer.public()));
        println!("k (in the link)        {}", b64(&offer.public()));
        println!("nonce                  {}", hex(&offer.nonce));
        println!("n (in the link)        {}", b64(&offer.nonce));
        println!("port                   {}", offer.port);
        println!("machine                {}", offer.machine);
        println!("account                {}", offer.account);
        println!("code                   {}", offer.code());
        println!("info                   {}", hex(&offer.info()));
        println!("ephemeral private key  {}", hex(&ephemeral.to_bytes()));
        println!(
            "plaintext              {}",
            String::from_utf8(plaintext.clone()).unwrap()
        );
        println!("sealed                 {}", hex(&sealed));
        println!("b (posted or pasted)   {}", b64(&sealed));
        // Pinned: a change of any byte of the protocol shows here.
        assert_eq!(
            offer.code(),
            include_str!("../tests/cli-login-vector.txt")
                .lines()
                .find_map(|l| l.strip_prefix("code "))
                .unwrap()
                .trim()
        );
        assert_eq!(
            b64(&sealed),
            include_str!("../tests/cli-login-vector.txt")
                .lines()
                .find_map(|l| l.strip_prefix("b "))
                .unwrap()
                .trim()
        );
        assert_eq!(offer.open(&b64(&sealed)).unwrap(), record);
        assert_eq!(sealed.len(), 65 + plaintext.len() + 16);
    }

    #[test]
    fn a_record_opens_only_with_its_own_key_and_its_own_nonce() {
        let (offer, ephemeral, record) = vector();
        let plaintext = serde_json::to_vec(&record).unwrap();
        let sealed = b64(&seal(
            &offer.secret.public_key(),
            &offer.info(),
            &plaintext,
            &ephemeral,
        )
        .unwrap());
        let other_nonce = Offer {
            secret: offer.secret.clone(),
            nonce: vec![9; 16],
            port: offer.port,
            machine: offer.machine.clone(),
            account: offer.account.clone(),
        };
        assert!(other_nonce
            .open(&sealed)
            .unwrap_err()
            .to_string()
            .contains("not made for this sign-in"));
        let other_key = Offer {
            secret: SecretKey::from_slice(&[0x33; 32]).unwrap(),
            nonce: offer.nonce.clone(),
            port: offer.port,
            machine: offer.machine.clone(),
            account: offer.account.clone(),
        };
        assert!(other_key.open(&sealed).is_err());
        let mut bent = unb64(&sealed).unwrap();
        *bent.last_mut().unwrap() ^= 1;
        assert!(offer.open(&b64(&bent)).is_err());
        assert!(offer.open("not a record").is_err());
    }

    /// THE BINDING. A link somebody else made (another one-time key) has another code, so the code THIS
    /// terminal shows, typed into the page that link opened, is refused there; and so has the same link
    /// for another account, or as another machine's. Catches: a code that leaves the key, the account,
    /// the machine's name, the nonce or the port out of what it is made of.
    #[test]
    fn the_code_is_of_this_terminals_key_and_link_and_of_the_account() {
        let (offer, _, _) = vector();
        let code = offer.code();
        assert_eq!(
            (code.len(), code.as_bytes()[4], code.as_bytes()[9]),
            (14, b'-', b'-')
        );
        assert!(code.bytes().all(|b| b == b'-' || ALPHABET.contains(&b)));
        // No letter that reads as another: catches an alphabet with 0, O, 1, I or L in it.
        assert!(!ALPHABET.iter().any(|b| b"0O1IL".contains(b)));
        let of = |public: &[u8], nonce: &[u8], port: u16, machine: &str, account: &str| {
            super::code(public, nonce, port, machine, account)
        };
        assert_eq!(
            code,
            of(
                &offer.public(),
                &offer.nonce,
                offer.port,
                "laptop.local",
                "alice"
            )
        );
        assert_ne!(
            code,
            of(
                &point(&SecretKey::from_slice(&[0x33; 32]).unwrap().public_key()),
                &offer.nonce,
                offer.port,
                "laptop.local",
                "alice"
            ),
            "another terminal's key"
        );
        assert_ne!(
            code,
            of(
                &offer.public(),
                &offer.nonce,
                offer.port,
                "laptop.local",
                "alicf"
            ),
            "another account"
        );
        assert_ne!(
            code,
            of(
                &offer.public(),
                &offer.nonce,
                offer.port,
                "laptop.locam",
                "alice"
            ),
            "another machine's name"
        );
        assert_ne!(
            code,
            of(
                &offer.public(),
                &[1; 16],
                offer.port,
                "laptop.local",
                "alice"
            )
        );
        assert_ne!(
            code,
            of(
                &offer.public(),
                &offer.nonce,
                offer.port + 1,
                "laptop.local",
                "alice"
            )
        );
        // (Where one name ends and the next begins is part of it.)
        assert_ne!(
            of(&offer.public(), &offer.nonce, offer.port, "ab", "c"),
            of(&offer.public(), &offer.nonce, offer.port, "a", "bc")
        );
        let link = offer.link("psibase.example");
        assert!(
            link.starts_with("https://supervisor.psibase.example/cli-login.html#v=3&k=")
                && link.ends_with(&format!("&p=49152&n={}&m=laptop.local", b64(&offer.nonce)))
        );
    }

    /// Catches: a machine's name that could carry words or markup into the page (it is shown there).
    #[test]
    fn a_machines_name_in_the_link_is_letters_digits_dots_and_hyphens() {
        assert_eq!(machine_name(b"Dans-MacBook.local"), "Dans-MacBook.local");
        assert_eq!(machine_name(b"a b&m=<i>x"), "a-b-m--i-x");
        assert_eq!(machine_name(b""), "unnamed");
        assert_eq!(machine_name(&[b'x'; 200]).len(), 63);
        let here = machine();
        assert!(
            !here.is_empty()
                && here.len() <= 63
                && here
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'),
            "{here}"
        );
    }

    #[test]
    fn a_record_is_checked_before_the_node_is_asked() {
        let (_, _, record) = vector();
        assert!(check(&record, "C0FFEE", 1_999_999_999, "alice").is_ok());
        assert!(check(&record, "c0ffee", 2_000_000_000, "alice")
            .unwrap_err()
            .to_string()
            .contains("expired"));
        assert!(check(&record, "decaf", 1, "alice")
            .unwrap_err()
            .to_string()
            .contains("another network"));
        assert!(check(&changed(&record, |r| r.v = 1), "c0ffee", 1, "alice")
            .unwrap_err()
            .to_string()
            .contains("different versions"));
        assert!(check(
            &changed(&record, |r| r.account = "Not An Account".into()),
            "c0ffee",
            1,
            "Not An Account"
        )
        .is_err());
        // Catches: a terminal that takes a record for another account than the one it showed the code for.
        let other = check(&record, "c0ffee", 1, "bob").unwrap_err().to_string();
        assert!(
            other.contains("is for the account alice") && other.contains("started for bob"),
            "{other}"
        );
    }

    // The account a record names is named by its NAME. The text of a
    // hashed account's number (`#...`) reads as an account to whoever
    // reads numbers; here it names none, also where the sign-in was
    // started for that same text. The hashed name is a name like any other.
    #[test]
    fn a_record_names_its_account_by_name_and_not_by_a_numbers_text() {
        let (_, _, record) = vector();
        let hashed = psibase::AccountNumber::from_exact("tkbznonku").unwrap();
        assert_eq!(hashed.to_string(), "#lahl5g6q6hxia");
        let naming = |text: &str| {
            check(
                &changed(&record, |r| r.account = text.into()),
                "c0ffee",
                1,
                text,
            )
        };
        assert!(naming("tkbznonku").is_ok());
        assert_eq!(
            naming("#lahl5g6q6hxia").unwrap_err().to_string(),
            "The response names no account."
        );
    }

    /// What opens and is not this version's record. Catches: a record with no key roots taken as a
    /// sign-in (the signing key alone), and a version difference said as "not a sign-in record".
    #[test]
    fn a_record_of_another_version_is_said_to_be_one_and_a_record_without_roots_is_no_record() {
        let (offer, ephemeral, record) = vector();
        let sealed = |text: &str| {
            b64(&seal(
                &offer.secret.public_key(),
                &offer.info(),
                text.as_bytes(),
                &ephemeral,
            )
            .unwrap())
        };
        let whole = String::from_utf8(serde_json::to_vec(&record).unwrap()).unwrap();
        assert_eq!(offer.open(&sealed(&whole)).unwrap(), record);
        let older = offer
            .open(&sealed(&whole.replacen("\"v\":3", "\"v\":2", 1)))
            .unwrap_err()
            .to_string();
        assert!(
            older.contains("different versions")
                && older.contains("version 2")
                && older.contains("Update the older one"),
            "{older}"
        );
        let cut = whole.find(",\"secret\"").unwrap();
        let bare = offer
            .open(&sealed(&format!("{}}}", &whole[..cut])))
            .unwrap_err()
            .to_string();
        assert!(bare.contains("not a sign-in record"), "{bare}");
        // A record of this version's number with what version 2 carried instead (the roots, no secret).
        let more = offer
            .open(&sealed(&format!(
                "{},\"roots\":{{\"enc\":\"{}\",\"sig\":\"{}\",\"master\":\"{}\"}}}}",
                &whole[..cut],
                "aa".repeat(64),
                "bb".repeat(64),
                "cc".repeat(32)
            )))
            .unwrap_err()
            .to_string();
        assert!(more.contains("not a sign-in record"), "{more}");
        // And no refusal repeats what arrived.
        for said in [&older, &bare, &more] {
            assert!(
                !said.contains("KwDiBf89")
                    && !said.contains(&"aa".repeat(8))
                    && !said.contains(&"cc".repeat(8)),
                "{said}"
            );
        }
    }

    /// Catches (planted: the `setrlimit` call taken out): `no_core_file` leaving the limit as it was, so that a
    /// crash of a process that holds keys writes them to a disk. The limit is first RAISED where the system
    /// lets this process raise it (most shells start with 0, which would pass with no call at all); where it
    /// cannot be raised the test can tell nothing and says so.
    #[test]
    fn a_process_that_holds_keys_writes_no_core_file() {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) };
        if limit.rlim_max == 0 {
            eprintln!("the core file limit cannot be raised here (hard limit 0): this test shows nothing on this machine");
        } else {
            limit.rlim_cur = limit.rlim_max.min(1 << 20);
            assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) }, 0);
            assert_ne!(core_file_limit(), 0, "the limit was raised for the test");
        }
        no_core_file().unwrap();
        assert_eq!(core_file_limit(), 0);
    }

    /// Catches: a record's keys left in memory after it is dropped, and the text handed to the vault left there.
    #[test]
    fn a_records_keys_are_overwritten_when_it_goes() {
        let (_, _, record) = vector();
        let for_vault = record.roots_for_the_vault().unwrap();
        assert!(
            for_vault.as_str().contains(&"dd".repeat(32))
                && for_vault.as_str().contains("\"account\":\"")
        );
        let mut gone = record.clone();
        gone.wipe_keys();
        assert_eq!(
            (gone.private_key.as_str(), gone.secret.as_str()),
            ("0".repeat(52).as_str(), "0".repeat(64).as_str())
        );
        // A secret that is not hex is not written into the text for the vault.
        assert!(changed(&record, |r| r.secret = "zz\",\"x\":\"".into())
            .roots_for_the_vault()
            .is_err());
    }

    /// A record with one thing changed. (A record is wiped when dropped, so none is taken apart.)
    fn changed(record: &Record, change: impl FnOnce(&mut Record)) -> Record {
        let mut other = record.clone();
        change(&mut other);
        other
    }

    fn request(port: u16, text: &str) -> std::io::Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.write_all(text.as_bytes())?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        Ok(reply)
    }

    /// A listener on a port the system picks, and what it hands out.
    fn listening(nonce: &[u8]) -> (Listener, mpsc::Receiver<Delivery>) {
        let (hand, deliveries) = mpsc::channel();
        let hand = move |delivery| hand.send(delivery).is_ok();
        (Listener::start(0, nonce, hand).unwrap(), deliveries)
    }

    fn post(port: u16, path: &str, b: &str, n: &str) -> std::io::Result<String> {
        let body = format!("b={b}&n={n}");
        request(
            port,
            &format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
        )
    }

    /// A LISTENER'S THREAD WAITS UNTIL SOMEBODY KNOCKS OR IT IS STOPPED, IS
    /// WOKEN BY EITHER, AND BY NOTHING ELSE. (Pairs of unix sockets stand
    /// for the port and its visitor: this test opens no port.)
    ///
    /// FAULTS CAUGHT: a wait with a time limit (the thread looking every
    /// 50 ms again); a stopper that wakes nobody; a knock that counts
    /// before a stop.
    #[test]
    fn a_listeners_thread_is_woken_by_a_knock_or_by_its_stopper_and_by_nothing_else() {
        // The wait of a listener's thread, on a thread: what it came to, as soon as it ended.
        let waiting = |door: UnixStream, stopped: UnixStream| {
            let (tx, woke) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(knock_or_stop(&door, &stopped));
            });
            woke
        };
        let limit = Duration::from_secs(10);

        // NOBODY KNOCKS AND NOBODY STOPS: the wait does not end. (For several times the 50 ms after
        // which the thread looked before.)
        let (door, mut knocker) = UnixStream::pair().unwrap();
        let (stopper, stopped) = Stopper::pair().unwrap();
        let woke = waiting(door, stopped);
        assert!(
            woke.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing happened and the wait ended"
        );
        // A KNOCK ends it.
        knocker.write_all(b"k").unwrap();
        assert_eq!(woke.recv_timeout(limit), Ok(Woke::Knock));
        drop(stopper);

        // THE STOPPER ends it: told to stop.
        let (door, _knocker) = UnixStream::pair().unwrap();
        let (stopper, stopped) = Stopper::pair().unwrap();
        let woke = waiting(door, stopped);
        stopper.stop();
        assert_eq!(woke.recv_timeout(limit), Ok(Woke::Stop));
        // And dropped (the listener is gone with the screen that had it).
        let (door, _knocker) = UnixStream::pair().unwrap();
        let (stopper, stopped) = Stopper::pair().unwrap();
        let woke = waiting(door, stopped);
        drop(stopper);
        assert_eq!(woke.recv_timeout(limit), Ok(Woke::Stop));

        // BOTH HAPPENED: the stop counts, and nobody is let in.
        let (door, mut knocker) = UnixStream::pair().unwrap();
        let (stopper, stopped) = Stopper::pair().unwrap();
        knocker.write_all(b"k").unwrap();
        stopper.stop();
        assert_eq!(knock_or_stop(&door, &stopped), Woke::Stop);
    }

    /// THE TAB WAITS FOR THE TERMINAL'S VERDICT IN A RECEIVE THAT BLOCKS,
    /// FOR AT MOST ITS LIMIT, which is 60 s.
    ///
    /// FAULTS CAUGHT: a wait shorter than its limit; a verdict that is
    /// not handed on; another limit than 60 s.
    #[test]
    fn the_tab_waits_for_the_terminals_verdict_until_it_comes_or_its_limit_is_over() {
        assert_eq!(VERDICT_WAIT, Duration::from_secs(60));
        let signed_in = || -> Verdict { Ok(("alice".to_string(), "psibase.example".to_string())) };
        // A verdict that is there already.
        let (verdict, answer) = mpsc::channel::<Verdict>();
        verdict.send(signed_in()).unwrap();
        assert_eq!(verdict_within(&answer, VERDICT_WAIT), Some(signed_in()));
        // One that another thread gives (the terminal's loop), told to when this one is about to wait.
        let (verdict, answer) = mpsc::channel::<Verdict>();
        let (go, told) = mpsc::channel::<()>();
        let terminal = std::thread::spawn(move || {
            let _ = told.recv();
            verdict.send(Err("expired".to_string())).unwrap();
        });
        go.send(()).unwrap();
        assert_eq!(
            verdict_within(&answer, VERDICT_WAIT),
            Some(Err("expired".to_string()))
        );
        terminal.join().unwrap();
        // The terminal dropped the delivery: no verdict, and the limit is not waited out.
        let (verdict, answer) = mpsc::channel::<Verdict>();
        drop(verdict);
        let started = std::time::Instant::now();
        assert_eq!(verdict_within(&answer, VERDICT_WAIT), None);
        assert!(started.elapsed() < VERDICT_WAIT / 2);
        // None comes: the wait is over at its limit, and not before.
        let (_verdict, answer) = mpsc::channel::<Verdict>();
        let (started, limit) = (std::time::Instant::now(), Duration::from_millis(60));
        assert_eq!(verdict_within(&answer, limit), None);
        assert!(started.elapsed() >= limit);
    }

    /// A LISTENER'S THREAD SAYS THAT THE TAB WAS ANSWERED WHEN THE TAB'S
    /// PAGE IS WRITTEN, AND NOT BEFORE; THE TERMINAL'S WAIT FOR THAT WORD
    /// ENDS WITH IT, OR AT ITS LIMIT, which is a second. (The tab is no
    /// socket: this test opens no port.)
    ///
    /// FAULTS CAUGHT: a thread that never says so (the wait is over at
    /// its limit then: it does not hang); a thread that says so before
    /// the page is written; a wait with no limit; a wait that is over
    /// before its limit; another limit than a second.
    #[test]
    fn a_listeners_thread_says_that_the_tab_was_answered_when_its_page_is_written_and_the_wait_for_that_has_a_limit(
    ) {
        assert_eq!(ANSWERED_WAIT, Duration::from_secs(1));
        let limit = Duration::from_secs(5);
        // THE VERDICT IS IN AND THE PAGE IS NOT WRITTEN (the tab takes nothing before it is let through):
        // the thread does not say that the tab was answered.
        let (tab, written, let_through) = HeldTab::new();
        let delivery = Delivery::with_a_tab(tab);
        let signed_in: Verdict = Ok(("alice".to_string(), "psibase.example".to_string()));
        delivery.verdict.send(signed_in).unwrap();
        let said_early = delivery.answered.recv_timeout(Duration::from_millis(300));
        assert!(
            said_early.is_err() && written.lock().unwrap().is_empty(),
            "the tab is said to be answered and its page is not written"
        );
        // THE PAGE IS WRITTEN: the thread says so, and the wait ends with that.
        let_through.send(()).unwrap();
        assert!(
            answered_within(&delivery.answered, limit),
            "the tab's page is written and its thread did not say so"
        );
        let page = String::from_utf8(written.lock().unwrap().clone()).unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
        assert!(page.ends_with("</html>"), "{page}");
        assert!(
            page.contains("The terminal is signed in as alice on psibase.example."),
            "{page}"
        );

        // A THREAD THAT NEVER SAYS SO, and is not gone: the wait is over at its limit, and not before.
        // (It waits on a thread of its own: a wait with no limit is seen here, and hangs nothing.)
        let (silent, answered) = mpsc::channel::<()>();
        let (tx, waited) = mpsc::channel();
        std::thread::spawn(move || {
            let (started, short) = (std::time::Instant::now(), Duration::from_millis(60));
            let said = answered_within(&answered, short);
            let _ = tx.send((said, started.elapsed() >= short));
        });
        assert_eq!(
            waited.recv_timeout(limit),
            Ok((false, true)),
            "what the wait for a thread that never says so came to, and whether it took its limit"
        );
        drop(silent);
        // THE THREAD IS GONE without a word: nothing is waited for.
        let (said, answered) = mpsc::channel::<()>();
        drop(said);
        let started = std::time::Instant::now();
        assert!(!answered_within(&answered, limit));
        assert!(started.elapsed() < limit / 2);
    }

    #[test]
    fn the_listener_answers_one_post_with_the_right_nonce_on_loopback_and_then_is_gone() {
        let nonce: Vec<u8> = (0u8..16).collect();
        let (listener, deliveries) = listening(&nonce);
        let port = listener.port;
        assert!(port >= 1024);
        // Not reachable by this machine's other addresses: only 127.0.0.1 is bound.
        if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("192.0.2.1:9").is_ok() {
                if let Ok(local) = socket.local_addr() {
                    if !local.ip().is_loopback() {
                        assert!(TcpStream::connect_timeout(
                            &(local.ip(), port).into(),
                            Duration::from_millis(300)
                        )
                        .is_err());
                    }
                }
            }
        }
        // Anything but the POST of the form to the path: 404, and it does not count.
        for other in [
            format!("GET {PATH} HTTP/1.1\r\nHost: x\r\n\r\n"),
            "GET /favicon.ico HTTP/1.1\r\nHost: x\r\n\r\n".to_string(),
            "POST /other HTTP/1.1\r\nHost: x\r\nContent-Length: 7\r\n\r\nb=1&n=2".to_string(),
        ] {
            let reply = request(port, &other).unwrap();
            assert!(reply.starts_with("HTTP/1.1 404"), "{reply}");
            assert!(
                reply.contains("Cache-Control: no-store")
                    && !reply.to_lowercase().contains("access-control")
            );
        }
        // Another nonce: refused, and the listener goes on waiting.
        let reply = post(port, PATH, "AAAA", "bm90IHRoZSBub25jZQ").unwrap();
        assert!(
            reply.starts_with("HTTP/1.1 403") && reply.contains("did not sign the terminal in")
        );
        assert!(deliveries.try_recv().is_err());
        // The one that counts: the tab is answered from the verdict, which
        // names the account and network as the terminal read them.
        let n = b64(&nonce);
        let poster = std::thread::spawn(move || post(port, PATH, "c2VhbGVk", &n).unwrap());
        let delivery = deliveries.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(delivery.sealed, "c2VhbGVk");
        delivery
            .verdict
            .send(Ok(("alice".to_string(), "psibase.example".to_string())))
            .unwrap();
        let reply = poster.join().unwrap();
        assert!(
            reply.starts_with("HTTP/1.1 200")
                && reply.contains("signed in as alice on psibase.example. You can close this tab."),
            "{reply}"
        );
        assert!(!reply.contains("<script") && reply.contains("Cache-Control: no-store"));
        // A second one: nobody listens any more.
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            post(port, PATH, "c2VhbGVk", &b64(&nonce)).is_err()
                || TcpStream::connect(("127.0.0.1", port)).is_err()
        );
    }

    #[test]
    fn each_hand_off_that_arrives_is_one_line_for_the_developer_that_says_only_whether_the_nonce_matched(
    ) {
        let nonce = vec![9u8; 16];
        let (lines_tx, lines) = mpsc::channel::<String>();
        let (hand, deliveries) = mpsc::channel();
        let hand = move |delivery| hand.send(delivery).is_ok();
        let listener = Listener::start_saying(0, &nonce, hand, move |line| {
            let _ = lines_tx.send(line.to_string());
        })
        .unwrap();
        let port = listener.port;
        // What is no hand-off is no line.
        request(port, "GET /favicon.ico HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        // Another nonce: a line that says it was refused.
        post(port, PATH, "c2VhbGVkLXNlY3JldA", "bm90IHRoZSBub25jZQ").unwrap();
        assert_eq!(
            lines.recv_timeout(Duration::from_secs(5)).unwrap(),
            "sign-in: hand-off received; its nonce did not match, and it was refused"
        );
        // This sign-in's: a line that says it matched.
        let n = b64(&nonce);
        let poster = std::thread::spawn(move || post(port, PATH, "c2VhbGVkLXNlY3JldA", &n));
        let delivery = deliveries.recv_timeout(Duration::from_secs(5)).unwrap();
        let line = lines.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(line, "sign-in: hand-off received; its nonce matched");
        delivery
            .verdict
            .send(Ok(("alice".to_string(), "psibase.example".to_string())))
            .unwrap();
        poster.join().unwrap().unwrap();
        // Two hand-offs, two lines; nothing of what was handed over, and no nonce.
        assert!(lines.try_recv().is_err());
        assert!(!line.contains("c2VhbGVkLXNlY3JldA") && !line.contains(&b64(&nonce)));
    }

    #[test]
    fn a_failed_verdict_is_a_page_that_says_to_look_at_the_terminal_and_a_stopped_listener_is_closed(
    ) {
        let nonce = vec![7u8; 16];
        let (listener, deliveries) = listening(&nonce);
        let (port, n) = (listener.port, b64(&nonce));
        let poster = std::thread::spawn(move || post(port, PATH, "eA", &n).unwrap());
        let delivery = deliveries.recv_timeout(Duration::from_secs(5)).unwrap();
        delivery.verdict.send(Err("expired".to_string())).unwrap();
        let reply = poster.join().unwrap();
        assert!(
            reply.contains("Not signed in")
                && reply.contains("Look at the terminal")
                && !reply.contains("expired")
        );
        let (listener, _deliveries) = listening(&nonce);
        let port = listener.port;
        listener.stop();
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "a paste came first: the port is closed"
        );
    }
}
