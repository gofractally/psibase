//! Signing in through the browser: the terminal's half of the hand-off.
//!
//! The design page has the whole of it ("Signing in to the terminal client
//! through the browser"). In short: clpsi makes a one-time P-256 key pair
//! and a nonce, listens on a port of 127.0.0.1, and shows a link to the
//! supervisor's page with the public key, the port and the nonce in its
//! FRAGMENT, and a code that is a checksum of those three. The page seals
//! the account's key to the one-time public key (HPKE, RFC 9180, base
//! mode: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM) and posts it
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
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What every hash and key of this protocol starts from.
pub const LABEL: &[u8] = b"psibase cli-login v1";
pub const VERSION: u32 = 1;
/// The path of the one request the listener answers, and of the page.
pub const PATH: &str = "/cli-login";
pub const PAGE: &str = "/cli-login.html";
/// The code's alphabet: 32 characters, none that looks like another
/// (no 0, 1, I, O).
pub const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

// ---------------------------------------------------------------------
// base64url, without padding

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn b64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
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
        let value = B64.iter().position(|b| *b == ch).ok_or_else(|| anyhow!("not base64url"))? as u32;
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
// HPKE, base mode, DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-256-GCM

const KEM_SUITE: &[u8] = b"KEM\x00\x10";
const HPKE_SUITE: &[u8] = b"HPKE\x00\x10\x00\x01\x00\x02";

fn extract(salt: &[u8], ikm: &[u8]) -> Vec<u8> {
    let salt = if salt.is_empty() { &[0u8; 32][..] } else { salt };
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, salt), ikm).as_ref().to_vec()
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
    expand(prk, &[&(len as u16).to_be_bytes()[..], b"HPKE-v1", suite, label, info].concat(), len)
}

/// A public key as HPKE and the link write it: the uncompressed point, 65 bytes.
pub fn point(public: &PublicKey) -> Vec<u8> {
    public.to_encoded_point(false).as_bytes().to_vec()
}

/// The AEAD key and nonce both sides derive: from the Diffie-Hellman of
/// the ephemeral key and the recipient's, the two public keys, and `info`.
fn key_schedule(dh: &[u8], enc: &[u8], recipient: &[u8], info: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let eae_prk = labeled_extract(KEM_SUITE, b"", b"eae_prk", dh);
    let shared = labeled_expand(KEM_SUITE, &eae_prk, b"shared_secret", &[enc, recipient].concat(), 32);
    let psk_id_hash = labeled_extract(HPKE_SUITE, b"", b"psk_id_hash", b"");
    let info_hash = labeled_extract(HPKE_SUITE, b"", b"info_hash", info);
    let context = [&[0u8][..], &psk_id_hash, &info_hash].concat();
    let secret = labeled_extract(HPKE_SUITE, &shared, b"secret", b"");
    (labeled_expand(HPKE_SUITE, &secret, b"key", &context, 32), labeled_expand(HPKE_SUITE, &secret, b"base_nonce", &context, 12))
}

fn aead_key(key: &[u8]) -> Result<aead::LessSafeKey> {
    Ok(aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, key).map_err(|_| anyhow!("the sealing key"))?))
}

/// Seals `plaintext` to `recipient` (what the PAGE does; here for tests,
/// the test vector and the stand-in). The sealed bytes are the ephemeral
/// public key (65 bytes) followed by the ciphertext and its 16-byte tag;
/// one message per key, no associated data.
pub fn seal(recipient: &PublicKey, info: &[u8], plaintext: &[u8], ephemeral: &SecretKey) -> Result<Vec<u8>> {
    let enc = point(&ephemeral.public_key());
    let dh = p256::ecdh::diffie_hellman(ephemeral.to_nonzero_scalar(), recipient.as_affine());
    let (key, nonce) = key_schedule(dh.raw_secret_bytes(), &enc, &point(recipient), info);
    let mut sealed = plaintext.to_vec();
    aead_key(&key)?
        .seal_in_place_append_tag(aead::Nonce::try_assume_unique_for_key(&nonce).unwrap(), aead::Aad::empty(), &mut sealed)
        .map_err(|_| anyhow!("sealing"))?;
    Ok([enc, sealed].concat())
}

/// Opens what was sealed to `recipient`'s public key with the same `info`.
pub fn open(recipient: &SecretKey, info: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < 65 + 16 {
        bail!("too short to be a sealed record");
    }
    let (enc, ciphertext) = sealed.split_at(65);
    let ephemeral = PublicKey::from_sec1_bytes(enc).map_err(|_| anyhow!("not a sealed record"))?;
    let dh = p256::ecdh::diffie_hellman(recipient.to_nonzero_scalar(), ephemeral.as_affine());
    let (key, nonce) = key_schedule(dh.raw_secret_bytes(), enc, &point(&recipient.public_key()), info);
    let mut buffer = ciphertext.to_vec();
    let plain = aead_key(&key)?
        .open_in_place(aead::Nonce::try_assume_unique_for_key(&nonce).unwrap(), aead::Aad::empty(), &mut buffer)
        .map_err(|_| anyhow!("it does not open with this terminal's one-time key"))?;
    Ok(plain.to_vec())
}

// ---------------------------------------------------------------------
// One sign-in: the one-time key, the nonce, the link, the code

/// What the page seals: JSON, UTF-8, these members and no others needed.
/// `privateKey` is the account's key as text: WIF for secp256k1 (what a
/// passkey account has), or a PKCS #8 PEM document. `expires` is seconds
/// since 1970.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub v: u32,
    pub chain: String,
    pub account: String,
    pub key_type: String,
    pub private_key: String,
    pub expires: u64,
}

pub struct Offer {
    pub secret: SecretKey,
    /// 16 bytes.
    pub nonce: Vec<u8>,
    pub port: u16,
}

pub fn random(len: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    ring::rand::SystemRandom::new().fill(&mut bytes).map_err(|_| anyhow!("no randomness"))?;
    Ok(bytes)
}

impl Offer {
    pub fn new(port: u16) -> Result<Offer> {
        let secret = loop {
            if let Ok(secret) = SecretKey::from_slice(&random(32)?) {
                break secret;
            }
        };
        Ok(Offer { secret, nonce: random(16)?, port })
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
        format!("https://supervisor.{root_host}{PAGE}#v={VERSION}&k={}&p={}&n={}", b64(&self.public()), self.port, b64(&self.nonce))
    }

    /// The code: a checksum of what the link carries. Not a secret.
    pub fn code(&self) -> String {
        code(&self.public(), &self.nonce, self.port)
    }

    /// Opens a sealed record (base64url, as posted or pasted) and reads it.
    pub fn open(&self, sealed: &str) -> Result<Record> {
        let sealed = unb64(sealed).map_err(|_| anyhow!("what arrived is not a response of the sign-in page"))?;
        let plain = open(&self.secret, &self.info(), &sealed)
            .map_err(|_| anyhow!("what arrived was not made for this sign-in: it does not open with this terminal's one-time key"))?;
        serde_json::from_slice(&plain).map_err(|_| anyhow!("what arrived opens, and is not a sign-in record"))
    }
}

/// The first 40 bits of SHA-256(LABEL || public key (65 bytes) || nonce
/// (16 bytes) || port (2 bytes, big-endian)), as 8 characters of
/// [`ALPHABET`], 5 bits each from the most significant, in two groups.
pub fn code(public: &[u8], nonce: &[u8], port: u16) -> String {
    let digest = Sha256::digest([LABEL, public, nonce, &port.to_be_bytes()[..]].concat());
    let bits = digest[..5].iter().fold(0u64, |acc, byte| acc << 8 | *byte as u64);
    let text: String = (0..8).map(|i| ALPHABET[(bits >> (35 - 5 * i) & 31) as usize] as char).collect();
    format!("{}-{}", &text[..4], &text[4..])
}

/// What is wrong with a record, before the node is asked whether the key
/// is the account's: in words, or nothing.
pub fn check(record: &Record, chain: &str, now_seconds: u64) -> Result<()> {
    if record.v != VERSION {
        bail!("The response was made by a sign-in page of another version ({}): this terminal speaks version {VERSION}.", record.v);
    }
    if record.expires <= now_seconds {
        bail!("The response had expired before it arrived. Start the sign-in again.");
    }
    if !chain.is_empty() && !record.chain.eq_ignore_ascii_case(chain) {
        bail!("The response is for another network than the one this terminal is connected to. Nothing was signed in.");
    }
    if psibase::AccountNumber::from_exact(&record.account).is_err() || record.account.is_empty() {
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
    pub verdict: mpsc::Sender<std::result::Result<(String, String), String>>,
}

pub struct Listener {
    pub port: u16,
    pub deliveries: mpsc::Receiver<Delivery>,
    stop: mpsc::Sender<()>,
}

fn html(title: &str, text: &str) -> String {
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title></head>\
         <body style=\"font-family: sans-serif; margin: 3em\"><h1>{}</h1><p>{}</p></body></html>",
        escape(title),
        escape(title),
        escape(text)
    )
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

pub const FAILED_PAGE: &str = "This did not sign the terminal in. Look at the terminal: it says why, and what to do.";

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
        body.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value.replace("%3D", "").replace("%3d", ""))
    };
    Some((field("b")?, field("n")?))
}

impl Listener {
    /// Listens on 127.0.0.1 (never another address) on `port` (0: one the
    /// system picks, which is above 1023). It answers `POST /cli-login`
    /// and nothing else; a POST with another nonce is refused and does not
    /// count; the first with the right nonce is handed out, and when its
    /// verdict is in the listener is done, whatever the verdict.
    pub fn start(port: u16, nonce: &[u8]) -> Result<Listener> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
            .map_err(|error| anyhow!("This terminal could not listen on 127.0.0.1 for the browser ({error})."))?;
        let port = listener.local_addr()?.port();
        if port < 1024 {
            bail!("This terminal could not listen on a port the sign-in page accepts (1024 to 65535).");
        }
        listener.set_nonblocking(true)?;
        let nonce = b64(nonce);
        let (deliveries_tx, deliveries) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        std::thread::spawn(move || loop {
            // Dropped or told to stop: the port is closed.
            match stopped.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                _ => return,
            }
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };
            let _ = stream.set_nonblocking(false);
            let Some((sealed, n)) = read_request(&mut stream) else {
                respond(&mut stream, "404 Not Found", &html("Not found", "Nothing is here."));
                continue;
            };
            if n != nonce {
                respond(&mut stream, "403 Forbidden", &html("Not signed in", FAILED_PAGE));
                continue;
            }
            let (verdict, answer) = mpsc::channel();
            if deliveries_tx.send(Delivery { sealed, verdict }).is_err() {
                respond(&mut stream, "410 Gone", &html("Not signed in", FAILED_PAGE));
                return;
            }
            // The terminal opens it, checks it and asks the node; the tab
            // waits for that.
            let waited = Instant::now();
            let outcome = loop {
                match answer.try_recv() {
                    Ok(outcome) => break Some(outcome),
                    Err(mpsc::TryRecvError::Disconnected) => break None,
                    Err(mpsc::TryRecvError::Empty) if waited.elapsed() > Duration::from_secs(60) => break None,
                    Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(30)),
                }
            };
            match outcome {
                Some(Ok((account, network))) => respond(
                    &mut stream,
                    "200 OK",
                    &html("Signed in", &format!("The terminal is signed in as {account} on {network}. You can close this tab.")),
                ),
                _ => respond(&mut stream, "200 OK", &html("Not signed in", FAILED_PAGE)),
            }
            // One delivery: the port is closed with the listener.
            return;
        });
        Ok(Listener { port, deliveries, stop })
    }

    /// Stops listening (a paste came first; the user gave up).
    pub fn stop(&self) {
        let _ = self.stop.send(());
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
        let offer = Offer { secret: SecretKey::from_slice(&[0x11; 32]).unwrap(), nonce: (0u8..16).collect(), port: 49152 };
        let ephemeral = SecretKey::from_slice(&[0x22; 32]).unwrap();
        let record = Record {
            v: 1,
            chain: "c0ffee".into(),
            account: "alice".into(),
            key_type: "secp256k1".into(),
            private_key: "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn".into(),
            expires: 2_000_000_000,
        };
        (offer, ephemeral, record)
    }

    /// The vector of the design page: `cargo test -p clpsi vector -- --nocapture` prints it.
    #[test]
    fn the_test_vector_of_the_specification() {
        let (offer, ephemeral, record) = vector();
        let plaintext = serde_json::to_vec(&record).unwrap();
        let sealed = seal(&offer.secret.public_key(), &offer.info(), &plaintext, &ephemeral).unwrap();
        println!("recipient private key  {}", hex(&offer.secret.to_bytes()));
        println!("recipient public key   {}", hex(&offer.public()));
        println!("k (in the link)        {}", b64(&offer.public()));
        println!("nonce                  {}", hex(&offer.nonce));
        println!("n (in the link)        {}", b64(&offer.nonce));
        println!("port                   {}", offer.port);
        println!("code                   {}", offer.code());
        println!("info                   {}", hex(&offer.info()));
        println!("ephemeral private key  {}", hex(&ephemeral.to_bytes()));
        println!("plaintext              {}", String::from_utf8(plaintext.clone()).unwrap());
        println!("sealed                 {}", hex(&sealed));
        println!("b (posted or pasted)   {}", b64(&sealed));
        // Pinned: a change of any byte of the protocol shows here.
        assert_eq!(offer.code(), include_str!("../tests/cli-login-vector.txt").lines().find_map(|l| l.strip_prefix("code ")).unwrap().trim());
        assert_eq!(b64(&sealed), include_str!("../tests/cli-login-vector.txt").lines().find_map(|l| l.strip_prefix("b ")).unwrap().trim());
        assert_eq!(offer.open(&b64(&sealed)).unwrap(), record);
        assert_eq!(sealed.len(), 65 + plaintext.len() + 16);
    }

    #[test]
    fn a_record_opens_only_with_its_own_key_and_its_own_nonce() {
        let (offer, ephemeral, record) = vector();
        let plaintext = serde_json::to_vec(&record).unwrap();
        let sealed = b64(&seal(&offer.secret.public_key(), &offer.info(), &plaintext, &ephemeral).unwrap());
        let other_nonce = Offer { secret: offer.secret.clone(), nonce: vec![9; 16], port: offer.port };
        assert!(other_nonce.open(&sealed).unwrap_err().to_string().contains("not made for this sign-in"));
        let other_key = Offer { secret: SecretKey::from_slice(&[0x33; 32]).unwrap(), nonce: offer.nonce.clone(), port: offer.port };
        assert!(other_key.open(&sealed).is_err());
        let mut bent = unb64(&sealed).unwrap();
        *bent.last_mut().unwrap() ^= 1;
        assert!(offer.open(&b64(&bent)).is_err());
        assert!(offer.open("not a record").is_err());
    }

    #[test]
    fn the_code_is_a_checksum_of_the_key_the_nonce_and_the_port() {
        let (offer, _, _) = vector();
        let code = offer.code();
        assert_eq!((code.len(), code.as_bytes()[4]), (9, b'-'));
        assert!(code.bytes().all(|b| b == b'-' || ALPHABET.contains(&b)));
        assert_ne!(code, super::code(&offer.public(), &offer.nonce, offer.port + 1));
        assert_ne!(code, super::code(&offer.public(), &[1; 16], offer.port));
        assert_ne!(code, super::code(&point(&SecretKey::from_slice(&[0x33; 32]).unwrap().public_key()), &offer.nonce, offer.port));
        let link = offer.link("psibase.example");
        assert!(link.starts_with("https://supervisor.psibase.example/cli-login.html#v=1&k=") && link.ends_with(&format!("&p=49152&n={}", b64(&offer.nonce))));
    }

    #[test]
    fn a_record_is_checked_before_the_node_is_asked() {
        let (_, _, record) = vector();
        assert!(check(&record, "C0FFEE", 1_999_999_999).is_ok());
        assert!(check(&record, "c0ffee", 2_000_000_000).unwrap_err().to_string().contains("expired"));
        assert!(check(&record, "decaf", 1).unwrap_err().to_string().contains("another network"));
        assert!(check(&Record { v: 2, ..record.clone() }, "c0ffee", 1).unwrap_err().to_string().contains("another version"));
        assert!(check(&Record { account: "Not An Account".into(), ..record }, "c0ffee", 1).is_err());
    }

    fn request(port: u16, text: &str) -> std::io::Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.write_all(text.as_bytes())?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        Ok(reply)
    }

    fn post(port: u16, path: &str, b: &str, n: &str) -> std::io::Result<String> {
        let body = format!("b={b}&n={n}");
        request(
            port,
            &format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
        )
    }

    #[test]
    fn the_listener_answers_one_post_with_the_right_nonce_on_loopback_and_then_is_gone() {
        let nonce: Vec<u8> = (0u8..16).collect();
        let listener = Listener::start(0, &nonce).unwrap();
        let port = listener.port;
        assert!(port >= 1024);
        // Not reachable by this machine's other addresses: only 127.0.0.1 is bound.
        if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("192.0.2.1:9").is_ok() {
                if let Ok(local) = socket.local_addr() {
                    if !local.ip().is_loopback() {
                        assert!(TcpStream::connect_timeout(&(local.ip(), port).into(), Duration::from_millis(300)).is_err());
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
            assert!(reply.contains("Cache-Control: no-store") && !reply.to_lowercase().contains("access-control"));
        }
        // Another nonce: refused, and the listener goes on waiting.
        let reply = post(port, PATH, "AAAA", "bm90IHRoZSBub25jZQ").unwrap();
        assert!(reply.starts_with("HTTP/1.1 403") && reply.contains("did not sign the terminal in"));
        assert!(listener.deliveries.try_recv().is_err());
        // The one that counts: the tab is answered from the verdict, which
        // names the account and network as the terminal read them.
        let n = b64(&nonce);
        let poster = std::thread::spawn(move || post(port, PATH, "c2VhbGVk", &n).unwrap());
        let delivery = listener.deliveries.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(delivery.sealed, "c2VhbGVk");
        delivery.verdict.send(Ok(("alice".to_string(), "psibase.example".to_string()))).unwrap();
        let reply = poster.join().unwrap();
        assert!(reply.starts_with("HTTP/1.1 200") && reply.contains("signed in as alice on psibase.example. You can close this tab."), "{reply}");
        assert!(!reply.contains("<script") && reply.contains("Cache-Control: no-store"));
        // A second one: nobody listens any more.
        std::thread::sleep(Duration::from_millis(200));
        assert!(post(port, PATH, "c2VhbGVk", &b64(&nonce)).is_err() || TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn a_failed_verdict_is_a_page_that_says_to_look_at_the_terminal_and_a_stopped_listener_is_closed() {
        let nonce = vec![7u8; 16];
        let listener = Listener::start(0, &nonce).unwrap();
        let (port, n) = (listener.port, b64(&nonce));
        let poster = std::thread::spawn(move || post(port, PATH, "eA", &n).unwrap());
        let delivery = listener.deliveries.recv_timeout(Duration::from_secs(5)).unwrap();
        delivery.verdict.send(Err("expired".to_string())).unwrap();
        let reply = poster.join().unwrap();
        assert!(reply.contains("Not signed in") && reply.contains("Look at the terminal") && !reply.contains("expired"));
        let listener = Listener::start(0, &nonce).unwrap();
        let port = listener.port;
        listener.stop();
        std::thread::sleep(Duration::from_millis(200));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "a paste came first: the port is closed");
    }
}
