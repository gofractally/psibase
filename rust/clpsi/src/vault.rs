//! The vault: where the user's keys are, and the only thing that signs.
//!
//! Nothing above it sees a private key: clpsi hands the vault a transaction
//! after it has shown the user what is being signed, and gets the signed
//! transaction back. No plugin and no view reaches it.
//!
//! PROTOTYPE: the vault is a trait with one back end, in this process: a
//! file per key under `~/.clpsi/keys`, encrypted under a passphrase
//! (PBKDF2-HMAC-SHA256, AES-256-GCM), readable by its owner only. Every key
//! is exportable. A separate process (and the OS keychain, hardware) comes
//! behind the same trait.

use crate::config::{write_private, Home};
use anyhow::{anyhow, bail, Context, Result};
use psibase::{AnyPrivateKey, SignedTransaction, Transaction};
use ring::{aead, pbkdf2, rand::SecureRandom};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::str::FromStr;

pub trait Vault {
    /// The names of the keys it holds.
    fn names(&self) -> Result<Vec<String>>;
    /// Makes a key. Returns its public key (PEM).
    fn generate(&mut self, name: &str, passphrase: &str) -> Result<String>;
    /// Takes in a key: the text of a PEM key file, or a WIF key. Returns its
    /// public key.
    fn import(&mut self, name: &str, key: &str, passphrase: &str) -> Result<String>;
    /// Gives a key out, as the text that was imported (a key file).
    fn export(&self, name: &str, passphrase: &str) -> Result<String>;
    fn public_key(&self, name: &str) -> Result<String>;
    /// Makes a key usable for signing until the vault is dropped.
    fn unlock(&mut self, name: &str, passphrase: &str) -> Result<()>;
    fn is_unlocked(&self, name: &str) -> bool;
    /// Signs a transaction with an unlocked key.
    fn sign(&self, name: &str, transaction: Transaction) -> Result<SignedTransaction>;
}

const ITERATIONS: u32 = 200_000;

#[derive(Serialize, Deserialize)]
struct KeyFile {
    public_key: String,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    /// The key's text, AES-256-GCM under the passphrase's key.
    ciphertext: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    if text.len() % 2 != 0 {
        bail!("not hex");
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| anyhow!("not hex")))
        .collect()
}

fn derive(passphrase: &str, salt: &[u8], iterations: u32) -> Result<aead::LessSafeKey> {
    let mut key = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(iterations).context("iterations")?,
        salt,
        passphrase.as_bytes(),
        &mut key,
    );
    Ok(aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &key).map_err(|_| anyhow!("key"))?))
}

/// The signing key a key's text describes. A PEM key is read by the
/// psibase library from a file, so it is put in one, private, for that long.
fn signing_key(home: &Home, text: &str) -> Result<AnyPrivateKey> {
    let text = text.trim();
    if psibase::looks_like_wif(text) {
        return AnyPrivateKey::from_str(text);
    }
    let path = home.path(format!("keys/.load-{}", std::process::id()));
    write_private(&path, text.as_bytes())?;
    let key = AnyPrivateKey::from_str(path.to_str().context("the key's path")?);
    let _ = std::fs::remove_file(&path);
    key.context("not a private key (a PEM key file or a WIF key)")
}

fn public_pem(key: &AnyPrivateKey) -> String {
    psibase::public_key_pem(&key.claim().rawData)
}

pub struct FileVault {
    home: Home,
    unlocked: HashMap<String, AnyPrivateKey>,
}

impl FileVault {
    pub fn new(home: &Home) -> FileVault {
        FileVault { home: home.clone(), unlocked: HashMap::new() }
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            bail!("a key's name is letters, digits, - and _: {name}");
        }
        Ok(self.home.path(format!("keys/{name}.key")))
    }

    fn read(&self, name: &str) -> Result<KeyFile> {
        let bytes = std::fs::read(self.path(name)?).with_context(|| format!("the vault has no key `{name}`"))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn decrypt(&self, name: &str, passphrase: &str) -> Result<String> {
        let file = self.read(name)?;
        let key = derive(passphrase, &unhex(&file.salt)?, file.iterations)?;
        let nonce = aead::Nonce::try_assume_unique_for_key(&unhex(&file.nonce)?).map_err(|_| anyhow!("nonce"))?;
        let mut data = unhex(&file.ciphertext)?;
        let plain = key
            .open_in_place(nonce, aead::Aad::from(name.as_bytes()), &mut data)
            .map_err(|_| anyhow!("wrong passphrase"))?;
        Ok(String::from_utf8(plain.to_vec())?)
    }
}

impl Vault for FileVault {
    fn names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.home.path("keys")) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str().and_then(|n| n.strip_suffix(".key")) {
                    names.push(name.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }

    fn generate(&mut self, name: &str, passphrase: &str) -> Result<String> {
        let (_public, private) = psibase::generate_keypair()?;
        self.import(name, &private, passphrase)
    }

    fn import(&mut self, name: &str, key: &str, passphrase: &str) -> Result<String> {
        let path = self.path(name)?;
        let signing = signing_key(&self.home, key)?;
        let public_key = public_pem(&signing);
        let random = ring::rand::SystemRandom::new();
        let (mut salt, mut nonce) = ([0u8; 16], [0u8; 12]);
        random.fill(&mut salt).map_err(|_| anyhow!("no randomness"))?;
        random.fill(&mut nonce).map_err(|_| anyhow!("no randomness"))?;
        let mut data = key.trim().as_bytes().to_vec();
        derive(passphrase, &salt, ITERATIONS)?
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(name.as_bytes()),
                &mut data,
            )
            .map_err(|_| anyhow!("encrypting"))?;
        let file = KeyFile {
            public_key: public_key.clone(),
            kdf: "pbkdf2-hmac-sha256/aes-256-gcm".to_string(),
            iterations: ITERATIONS,
            salt: hex(&salt),
            nonce: hex(&nonce),
            ciphertext: hex(&data),
        };
        write_private(&path, &serde_json::to_vec_pretty(&file)?)?;
        self.unlocked.insert(name.to_string(), signing);
        Ok(public_key)
    }

    fn export(&self, name: &str, passphrase: &str) -> Result<String> {
        self.decrypt(name, passphrase)
    }

    fn public_key(&self, name: &str) -> Result<String> {
        Ok(self.read(name)?.public_key)
    }

    fn unlock(&mut self, name: &str, passphrase: &str) -> Result<()> {
        let text = self.decrypt(name, passphrase)?;
        let key = signing_key(&self.home, &text)?;
        self.unlocked.insert(name.to_string(), key);
        Ok(())
    }

    fn is_unlocked(&self, name: &str) -> bool {
        self.unlocked.contains_key(name)
    }

    fn sign(&self, name: &str, transaction: Transaction) -> Result<SignedTransaction> {
        let key = self.unlocked.get(name).with_context(|| format!("the key `{name}` is locked"))?;
        psibase::sign_transaction(transaction, std::slice::from_ref(key)).map_err(|e| anyhow!("signing: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("clpsi-vault-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        Home(dir)
    }

    #[test]
    fn a_key_is_kept_encrypted_and_comes_out_as_it_went_in() {
        let home = home("roundtrip");
        let mut vault = FileVault::new(&home);
        let public = vault.generate("alice", "correct horse").unwrap();
        assert!(public.contains("PUBLIC KEY"));
        assert_eq!(vault.names().unwrap(), ["alice"]);
        let stored = std::fs::read_to_string(home.path("keys/alice.key")).unwrap();
        assert!(!stored.contains("PRIVATE KEY"));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(home.path("keys/alice.key")).unwrap().permissions().mode() & 0o777, 0o600);

        let exported = vault.export("alice", "correct horse").unwrap();
        assert!(exported.contains("PRIVATE KEY"));
        assert!(vault.export("alice", "wrong").is_err());

        // Another start of the program: locked until the passphrase is given.
        let mut again = FileVault::new(&home);
        assert!(!again.is_unlocked("alice"));
        assert!(again.unlock("alice", "wrong").is_err());
        again.unlock("alice", "correct horse").unwrap();
        assert_eq!(again.public_key("alice").unwrap(), public);
        // The exported file imports as the same key.
        assert_eq!(again.import("copy", &exported, "other").unwrap(), public);
    }
}
