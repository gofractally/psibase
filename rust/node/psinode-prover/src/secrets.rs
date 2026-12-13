//! The node's passphrase-encrypted store, `<database>/secrets`
//! (`libraries/psibase/native/src/Secrets.cpp`). It holds the PINs of the
//! PKCS #11 tokens the operator unlocked, so that the node can unlock them
//! again when it restarts.
//!
//! File format, as the C++ writes it:
//!
//! ```text
//! 00 cf 88 's'  01 00 00 00        magic, version (u32 LE)
//! salt[16]  logN u32  r u32  p u32  scrypt parameters (LE)
//! iv[12]                           u32 LE fixed part (0) ‖ u64 LE counter
//! ciphertext                       AES-256-GCM of pssz(Vec<KeyValue>)
//! tag[16]
//! ```
//!
//! The key is `scrypt(passphrase, salt, N = 2^logN, r, p)`, 32 bytes; the
//! first 36 bytes (magic through the scrypt parameters) are the additional
//! authenticated data. New files use logN 14, r 8, p 1.
//!
//! Every time the file is opened a new salt is drawn and with it a new key,
//! and the counter starts again at 0: the pair (key, iv) is never used
//! twice.

use crate::Error;
use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::Aes256Gcm;
use rand_core::RngCore;
use std::path::{Path, PathBuf};

const PREFIX: [u8; 8] = [0, 0xcf, 0x88, b's', 1, 0, 0, 0];
const SALT_SIZE: usize = 16;
const PARAMS_SIZE: usize = SALT_SIZE + 12;
const IV_SIZE: usize = 12;
const TAG_SIZE: usize = 16;

/// The memory OpenSSL 3's scrypt allows by default (`maxmem_bytes` in
/// `providers/implementations/kdfs/scrypt.c`): the C++ node fails to derive
/// the key for parameters beyond it ("memory limit exceeded"), so a file
/// with such parameters is not one it can read. Checked against the
/// `openssl kdf` command of OpenSSL 3.6.3: N = 2^20, r = 8 is the largest N
/// it takes with r = 8.
const SCRYPT_MAX_MEM: u128 = 1025 * 1024 * 1024;

#[derive(Clone)]
struct SCryptParams {
    salt: [u8; SALT_SIZE],
    logn: u32,
    r: u32,
    p: u32,
}

impl SCryptParams {
    fn new() -> Self {
        let mut salt = [0u8; SALT_SIZE];
        rand_core::OsRng.fill_bytes(&mut salt);
        SCryptParams {
            salt,
            logn: 14,
            r: 8,
            p: 1,
        }
    }

    fn read(data: &[u8]) -> Self {
        let le = |pos: usize| u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
        SCryptParams {
            salt: data[..SALT_SIZE].try_into().unwrap(),
            logn: le(SALT_SIZE),
            r: le(SALT_SIZE + 4),
            p: le(SALT_SIZE + 8),
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&self.logn.to_le_bytes());
        out.extend_from_slice(&self.r.to_le_bytes());
        out.extend_from_slice(&self.p.to_le_bytes());
    }
}

/// Whether the C++ node derives a key with these parameters: its own check
/// (`deriveKey`: logN at most 63) and then OpenSSL's.
fn check_params(params: &SCryptParams) -> Result<(), Error> {
    if params.logn > 63 {
        return Err(Error::Secrets("invalid scrypt parameters".into()));
    }
    let failed = || Error::Secrets("failed to derive key".into());
    let (r, p) = (params.r as u128, params.p as u128);
    // N must be a power of two greater than 1.
    if params.logn == 0 || r == 0 || p == 0 {
        return Err(failed());
    }
    let n = 1u128 << params.logn;
    if p * r > (1u128 << 30) - 1 || (16 * r <= 63 && n >= 1u128 << (16 * r)) {
        return Err(failed());
    }
    if p * 128 * r + 128 * r * (n + 2) > SCRYPT_MAX_MEM {
        return Err(failed());
    }
    Ok(())
}

fn derive_key(passphrase: &[u8], params: &SCryptParams) -> Result<[u8; 32], Error> {
    check_params(params)?;
    let failed = || Error::Secrets("failed to derive key".into());
    let scrypt_params =
        scrypt::Params::new(params.logn as u8, params.r, params.p, 32).map_err(|_| failed())?;
    let mut key = [0u8; 32];
    scrypt::scrypt(passphrase, &params.salt, &scrypt_params, &mut key).map_err(|_| failed())?;
    Ok(key)
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct KeyValue {
    key: Vec<u8>,
    value: Vec<u8>,
}

struct EncryptedFileInfo {
    params: SCryptParams,
    key: [u8; 32],
    iv_invocation: u64,
    filename: PathBuf,
}

impl Drop for EncryptedFileInfo {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

fn write_encrypted_file(info: &EncryptedFileInfo, data: &[u8]) -> Result<(), Error> {
    let error = || {
        Error::Secrets(format!(
            "Failed to write encrypted file: {}",
            info.filename.display()
        ))
    };
    let mut buffer =
        Vec::with_capacity(PREFIX.len() + PARAMS_SIZE + IV_SIZE + data.len() + TAG_SIZE);
    buffer.extend_from_slice(&PREFIX);
    info.params.write(&mut buffer);
    let additional_data_size = buffer.len();
    // iv_fixed (always 0), then the invocation counter
    buffer.extend_from_slice(&0u32.to_le_bytes());
    buffer.extend_from_slice(&info.iv_invocation.to_le_bytes());
    let iv_end = buffer.len();
    buffer.extend_from_slice(data);
    let (head, body) = buffer.split_at_mut(iv_end);
    let cipher = Aes256Gcm::new_from_slice(&info.key).map_err(|_| error())?;
    let tag = cipher
        .encrypt_in_place_detached(
            aes_gcm::Nonce::from_slice(&head[additional_data_size..]),
            &head[..additional_data_size],
            body,
        )
        .map_err(|_| error())?;
    buffer.extend_from_slice(&tag);
    std::fs::write(&info.filename, &buffer).map_err(|_| error())
}

/// The decrypted contents, read with the parameters in the file
fn read_encrypted_file(file: &Path, passphrase: &[u8]) -> Result<Vec<u8>, Error> {
    let error = || Error::Secrets(format!("Failed to read encrypted file: {}", file.display()));
    let data = std::fs::read(file).map_err(|_| error())?;
    let nondata_size = PREFIX.len() + PARAMS_SIZE + IV_SIZE + TAG_SIZE;
    if data.len() < nondata_size || data[..PREFIX.len()] != PREFIX {
        return Err(error());
    }
    let params = SCryptParams::read(&data[PREFIX.len()..]);
    let additional_data_size = PREFIX.len() + PARAMS_SIZE;
    let (additional_data, rest) = data.split_at(additional_data_size);
    let (iv, rest) = rest.split_at(IV_SIZE);
    let (ciphertext, tag) = rest.split_at(rest.len() - TAG_SIZE);
    let mut master_key = derive_key(passphrase, &params)?;
    let cipher = Aes256Gcm::new_from_slice(&master_key).map_err(|_| error())?;
    master_key.fill(0);
    let mut result = ciphertext.to_vec();
    cipher
        .decrypt_in_place_detached(
            aes_gcm::Nonce::from_slice(iv),
            additional_data,
            &mut result,
            aes_gcm::Tag::from_slice(tag),
        )
        .map_err(|_| error())?;
    Ok(result)
}

/// C++ `psibase::Secrets`
pub struct Secrets {
    /// `None`: nothing is stored on disk (no file and no passphrase)
    file: Option<EncryptedFileInfo>,
    /// Sorted by key
    items: Vec<KeyValue>,
}

impl Secrets {
    /// Opens `file` with `passphrase`. If the file exists it must decrypt
    /// (an empty passphrase is a passphrase like any other). If it does not
    /// exist, a passphrase means it will be created by the first
    /// [`put`](Self::put), and an empty passphrase means the secrets are
    /// kept in memory only.
    pub fn new(file: &Path, passphrase: &[u8]) -> Result<Self, Error> {
        let items = if file.exists() {
            let data = read_encrypted_file(file, passphrase)?;
            psio::from_pssz::<Vec<KeyValue>>(&data).map_err(|_| {
                Error::Secrets(format!("Failed to read encrypted file: {}", file.display()))
            })?
        } else if !passphrase.is_empty() {
            Vec::new()
        } else {
            return Ok(Secrets {
                file: None,
                items: Vec::new(),
            });
        };
        // A new salt, and so a new key, for everything this process writes.
        let params = SCryptParams::new();
        let key = derive_key(passphrase, &params)?;
        Ok(Secrets {
            file: Some(EncryptedFileInfo {
                params,
                key,
                iv_invocation: 0,
                filename: file.to_path_buf(),
            }),
            items,
        })
    }

    fn flush(&mut self) -> Result<(), Error> {
        if let Some(file) = &mut self.file {
            write_encrypted_file(file, &psio::to_pssz(&self.items))?;
            file.iv_invocation += 1;
        }
        Ok(())
    }

    fn position(&self, key: &[u8]) -> Result<usize, usize> {
        self.items
            .binary_search_by(|item| item.key.as_slice().cmp(key))
    }

    pub fn get(&self, key: &[u8]) -> Option<&[u8]> {
        self.position(key)
            .ok()
            .map(|pos| self.items[pos].value.as_slice())
    }

    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), Error> {
        match self.position(key) {
            Ok(pos) => self.items[pos].value = value.to_vec(),
            Err(pos) => self.items.insert(
                pos,
                KeyValue {
                    key: key.to_vec(),
                    value: value.to_vec(),
                },
            ),
        }
        self.flush()
    }

    pub fn remove(&mut self, key: &[u8]) -> Result<(), Error> {
        if let Ok(pos) = self.position(key) {
            self.items.remove(pos);
            self.flush()?;
        }
        Ok(())
    }

    /// Every key, in order (not in the C++ interface; for tools and tests)
    pub fn keys(&self) -> impl Iterator<Item = &[u8]> {
        self.items.iter().map(|item| item.key.as_slice())
    }
}

/// What the node stores for an unlocked PKCS #11 token (C++
/// `UnlockKeyringRow`, `programs/psinode/main.cpp:455`)
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct UnlockKeyringRow {
    /// The token's URI ([`crate::pkcs11_uri::make_uri`])
    pub device: String,
    pub pin: String,
}

/// The key in the secrets file of a token's [`UnlockKeyringRow`] (C++
/// `pkcs11TokenKey`): `to_key((0u16, 0u8, uri))`
pub fn pkcs11_token_key(uri: &str) -> Vec<u8> {
    psio::to_key(&(0u16, 0u8, uri.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The cases of libraries/psibase/native/tests/SecretsTests.cpp
    struct TempDirectory(PathBuf);
    impl TempDirectory {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "psinode-rs-prover-secrets-{}-{}",
                name,
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDirectory(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join("secrets")
        }
    }
    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn put_get_remove() {
        let dir = TempDirectory::new("put");
        let mut secrets = Secrets::new(&dir.file(), b"open sesame").unwrap();
        secrets.put(b"a", b"value").unwrap();
        assert_eq!(secrets.get(b"a"), Some(&b"value"[..]));
        secrets.remove(b"a").unwrap();
        assert_eq!(secrets.get(b"a"), None);
    }

    #[test]
    fn load() {
        let dir = TempDirectory::new("load");
        {
            let mut secrets = Secrets::new(&dir.file(), b"open sesame").unwrap();
            secrets.put(b"b", b"2").unwrap();
            secrets.put(b"a", b"value").unwrap();
            secrets.put(b"c", b"3").unwrap();
        }
        {
            let mut secrets = Secrets::new(&dir.file(), b"open sesame").unwrap();
            assert_eq!(secrets.get(b"a"), Some(&b"value"[..]));
            assert_eq!(secrets.keys().collect::<Vec<_>>(), [b"a", b"b", b"c"]);
            secrets.remove(b"a").unwrap();
        }
        {
            let secrets = Secrets::new(&dir.file(), b"open sesame").unwrap();
            assert_eq!(secrets.get(b"a"), None);
            assert_eq!(secrets.get(b"b"), Some(&b"2"[..]));
        }
    }

    #[test]
    fn wrong_passphrase() {
        let dir = TempDirectory::new("wrong");
        {
            let mut secrets = Secrets::new(&dir.file(), b"open sesame").unwrap();
            secrets.put(b"a", b"value").unwrap();
        }
        let err = Secrets::new(&dir.file(), b"open sez me").err().unwrap();
        assert!(err
            .to_string()
            .starts_with("Failed to read encrypted file: "));
    }

    #[test]
    fn temporary() {
        let dir = TempDirectory::new("temporary");
        {
            let mut secrets = Secrets::new(&dir.file(), b"").unwrap();
            secrets.put(b"a", b"value").unwrap();
            assert_eq!(secrets.get(b"a"), Some(&b"value"[..]));
            assert!(!dir.file().exists());
        }
        let secrets = Secrets::new(&dir.file(), b"").unwrap();
        assert_eq!(secrets.get(b"a"), None);
    }

    #[test]
    fn a_new_file_is_written_by_the_first_put() {
        let dir = TempDirectory::new("first");
        let mut secrets = Secrets::new(&dir.file(), b"pw").unwrap();
        assert!(!dir.file().exists());
        secrets.put(b"k", b"v").unwrap();
        let first = std::fs::read(dir.file()).unwrap();
        assert_eq!(first[..8], PREFIX);
        assert_eq!(first[24..36], [14, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(first[36..48], [0u8; 12]);
        secrets.put(b"k", b"w").unwrap();
        let second = std::fs::read(dir.file()).unwrap();
        // The same key, so the counter moved.
        assert_eq!(second[36..48], [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(first[..36], second[..36]);
    }

    #[test]
    fn refuses_what_openssl_refuses() {
        let params = |logn, r, p| SCryptParams {
            salt: [0; 16],
            logn,
            r,
            p,
        };
        // Each line was tried with `openssl kdf ... SCRYPT` of OpenSSL 3.6.3
        // (the library the reference psinode links is OpenSSL 3).
        assert!(check_params(&params(14, 8, 1)).is_ok());
        assert!(check_params(&params(16, 8, 1)).is_ok());
        assert!(check_params(&params(20, 8, 1)).is_ok());
        assert!(check_params(&params(21, 8, 1)).is_err());
        assert!(check_params(&params(20, 9, 1)).is_err());
        assert!(check_params(&params(1, 1, 1)).is_ok());
        assert!(check_params(&params(15, 1, 1)).is_ok());
        assert!(check_params(&params(16, 1, 1)).is_err());
        assert!(check_params(&params(0, 8, 1)).is_err());
        assert!(check_params(&params(14, 0, 1)).is_err());
        assert!(check_params(&params(64, 8, 1)).is_err());
        // The same key as openssl derives
        let key = derive_key(b"x", &params(14, 8, 1)).unwrap();
        assert_eq!(
            key.iter().map(|b| format!("{b:02X}")).collect::<String>(),
            "2D722D77D99CAEEE7CDD3C7E29093D2557CDDBAF245030401EBC806801B47B8F"
        );
    }
}
