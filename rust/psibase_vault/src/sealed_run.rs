//! A sealed run's rules that need no runtime, in a terminal's vault: what
//! the browser's vault holds in packages/user/Vault/ui/src/sealed/
//! (`records.ts`, `module.ts`, `op.ts`), here.
//!
//! A SEALED MODULE is wasm an app publishes on its site. The vault runs it
//! on records THAT MODULE of THAT APP sealed for the account, and seals
//! what it answers. The module sees opened bytes and never a key; whoever
//! asked sees sealed bytes and the module's result. The running itself is
//! the vault's host's (psicl: `src/sealed_run.rs`); what is here is what a
//! record is, what bytes are a module's, and the bounds of one call.
//!
//! WHAT IS MADE HERE MUST BE WHAT THE BROWSER MAKES, byte for byte except
//! for the nonce, so that a record sealed by either opens in the other:
//!
//! ```text
//!   run key = K(P, 15, app u64le, SHA-256(the module's bytes))     crate::sealing, `K`       (records.ts `sealedRunKey`)
//!   record  = u8(1) || nonce[12] || AES-256-GCM(run key, nonce, plain), bound to "psibase/vault/sealed-run/v1"
//!   packed  = u32le(count) || count x (u32le(length) || bytes) || the rest                    (module.ts `pack`)
//! ```
//!
//! The run key is made, used and wiped where P is held
//! ([`crate::roots::Roots::sealed_run`]). Nothing here answers it.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use psio::{PsszPack, PsszUnpack};

// MIRRORED: packages/user/Vault/ui/src/sealed/module.ts, the constants of the same names. Change both together.
pub const INTERFACE_VERSION: u32 = 1;
pub const MAX_LIBRARIES: usize = 4;
pub const MAX_MODULE: usize = 8 * 1024 * 1024;
pub const MAX_PAGES: u64 = 256;
pub const MAX_RECORDS: usize = 4096;
pub const MAX_INPUT: usize = 4 * 1024 * 1024;
pub const MAX_OUTPUT: usize = 4 * 1024 * 1024;

// MIRRORED: packages/user/Vault/ui/src/sealed/records.ts, the constants of the same names. Change both together.
const RECORD_VERSION: u8 = 1;
const NONCE: usize = 12;
const TAG: usize = 16;
pub const RECORD_OVERHEAD: usize = 1 + NONCE + TAG;
const DOMAIN: &[u8] = b"psibase/vault/sealed-run/v1";

pub mod fault {
    pub const BAD: &str = "not a sealed run's";
}

/// Safety: the app is the host's word (its broker's stamp of whose plugin
/// asked) and `module` is the SHA-256 the host made of the bytes it runs.
/// Neither is a plugin's word.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Records {
    pub app: String,
    pub module: Vec<u8>,
    pub records: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Opened {
    pub not_sealed_here: Option<u32>,
    pub records: Vec<Vec<u8>>,
}

fn sealed(key: &[u8; 32], nonce: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let data = Aes256Gcm::new(key.into())
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plain,
                aad: DOMAIN,
            },
        )
        .ok()?;
    Some([&[RECORD_VERSION][..], nonce, &data].concat())
}

fn opened(key: &[u8; 32], record: &[u8]) -> Option<Vec<u8>> {
    if record.len() < RECORD_OVERHEAD || record[0] != RECORD_VERSION {
        return None;
    }
    Aes256Gcm::new(key.into())
        .decrypt(
            Nonce::from_slice(&record[1..1 + NONCE]),
            Payload {
                msg: &record[1 + NONCE..],
                aad: DOMAIN,
            },
        )
        .ok()
}

/// Safety: records are opened or sealed only for the account whose
/// secret is held (`held` is its number), under the key of `asked.module`
/// in `asked.app`. The key is not answered.
pub(crate) fn records(
    secret: &crate::sealing::VaultSecret,
    chain: &[u8; 32],
    name: &str,
    held: u64,
    open: bool,
    asked: &Records,
    entropy: &[u8],
) -> Result<Opened, String> {
    let bad = |why: &str| format!("{}: {why}", fault::BAD);
    if held == 0 || crate::sealing::number_of(name) != held {
        return Err(bad("the account is not the one whose secret is held"));
    }
    let app = crate::sealing::number_of(&asked.app);
    if app == 0 {
        return Err(bad("the app is not an account's name"));
    }
    let module: [u8; 32] = asked.module[..]
        .try_into()
        .map_err(|_| bad("a module's hash is 32 bytes"))?;
    if !open && entropy.len() != NONCE * asked.records.len() {
        return Err(bad("sealing takes 12 bytes of randomness for each record"));
    }
    secret.with_run_key(chain, held, app, &module, |key| {
        let mut done = Vec::with_capacity(asked.records.len());
        for (index, record) in asked.records.iter().enumerate() {
            let one = match open {
                true => opened(key, record),
                false => sealed(key, &entropy[NONCE * index..NONCE * (index + 1)], record),
            };
            match one {
                Some(bytes) => done.push(bytes),
                None if open => {
                    // (What opened before this one is overwritten. That it is gone from this memory is
                    // nothing a test shows: a test reads no memory that was let go.)
                    done.iter_mut().for_each(|plain| plain.fill(0));
                    return Ok(Opened {
                        not_sealed_here: Some(index as u32),
                        records: Vec::new(),
                    });
                }
                None => return Err(bad("a record could not be sealed")),
            }
        }
        Ok(Opened {
            not_sealed_here: None,
            records: done,
        })
    })
}

/// MIRRORED: module.ts `pack`.
pub fn pack(records: &[Vec<u8>], rest: &[u8]) -> Vec<u8> {
    let mut out = (records.len() as u32).to_le_bytes().to_vec();
    for record in records {
        out.extend_from_slice(&(record.len() as u32).to_le_bytes());
        out.extend_from_slice(record);
    }
    out.extend_from_slice(rest);
    out
}

/// MIRRORED: module.ts `unpack`.
pub fn unpack(bytes: &[u8]) -> Option<(Vec<Vec<u8>>, Vec<u8>)> {
    let number = |at: usize| -> Option<usize> {
        let four: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_le_bytes(four) as usize)
    };
    let count = number(0)?;
    if count > MAX_RECORDS {
        return None;
    }
    let mut records = Vec::with_capacity(count);
    let mut at = 4;
    for _ in 0..count {
        let length = number(at)?;
        at += 4;
        records.push(bytes.get(at..at.checked_add(length)?)?.to_vec());
        at += length;
    }
    Some((records, bytes[at..].to_vec()))
}

/// MIRRORED: op.ts `sealedRunAsked`, how the input a module is handed is
/// counted from each record's length as it is sealed.
pub fn opened_size(records: impl Iterator<Item = usize>, args: usize) -> usize {
    records.fold(4usize.saturating_add(args), |sum, sealed| {
        sum.saturating_add(4 + sealed.saturating_sub(RECORD_OVERHEAD))
    })
}

const START_SECTION: u8 = 8;
const MEMORY_SECTION: u8 = 5;
const HAS_MOST: u8 = 1;
pub const NOT_WASM: &str = "not a WebAssembly module";

/// MIRRORED: module.ts `leb`.
fn leb(bytes: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for (i, byte) in bytes.get(at..)?.iter().take(5).enumerate() {
        value += u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return (value < 1 << 32).then_some((value, at + i + 1));
        }
    }
    None
}

/// Safety: read from the bytes alone, before anything of them is
/// compiled. A sealed module has no start function, and one memory of its
/// own that states its most pages, at most [`MAX_PAGES`], and is neither
/// shared nor 64-bit.
///
/// MIRRORED: packages/user/Vault/ui/src/sealed/module.ts `binaryFault`,
/// branch for branch and word for word. Change both together.
pub fn binary_fault(bytes: &[u8]) -> Option<String> {
    let not_wasm = || Some(NOT_WASM.to_string());
    if bytes.len() > MAX_MODULE {
        return Some(format!("a sealed module is at most {MAX_MODULE} bytes"));
    }
    if !bytes.starts_with(&[0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]) {
        return not_wasm();
    }
    let mut memories = 0;
    let mut at = 8;
    while at < bytes.len() {
        let id = bytes[at];
        let Some((length, body)) = leb(bytes, at + 1) else {
            return not_wasm();
        };
        let length = length as usize;
        if length > bytes.len() - body {
            return not_wasm();
        }
        if id == START_SECTION {
            return Some("a sealed module has no start function".to_string());
        }
        if id == MEMORY_SECTION {
            let Some((count, mut next)) = leb(bytes, body) else {
                return not_wasm();
            };
            for _ in 0..count {
                let Some((_, after_least)) = leb(bytes, next + 1) else {
                    return not_wasm();
                };
                if bytes[next] != HAS_MOST {
                    return Some("a sealed module's memory states its most pages, and is neither shared nor 64-bit".to_string());
                }
                let Some((most, after_most)) = leb(bytes, after_least) else {
                    return not_wasm();
                };
                if most > MAX_PAGES {
                    return Some(format!(
                        "a sealed module's memory is at most {MAX_PAGES} pages"
                    ));
                }
                next = after_most;
                memories += 1;
            }
            if next > body + length {
                return not_wasm();
            }
        }
        at = body + length;
    }
    (memories != 1).then(|| "a sealed module has one memory of its own".to_string())
}
