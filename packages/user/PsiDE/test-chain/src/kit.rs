//! Pinned package bytes are never edited on disk or exposed as release inputs.
//! The native ABI does not require a memory export. Wasmi's public memory API
//! does, so add that single export in an ephemeral copy after checking identity.
use psibase::{sha256, AccountNumber};
use serde::Deserialize;
use std::collections::BTreeMap;
use wasmi::{Engine, Module};

pub const MANIFEST: &str = include_str!("../kit/services.json");
pub const FIXTURE: &[u8] = include_bytes!("../kit/native.json");
#[derive(Deserialize)]
struct Entry {
    account: String,
    sha256: String,
    size: usize,
    schema: Option<String>,
}
#[derive(Deserialize)]
struct Manifest {
    services: Vec<Entry>,
}
pub type Modules = BTreeMap<u64, Module>;

fn assets_schema() -> [(&'static str, &'static [u8]); 5] {
    macro_rules! schemas {($($name:literal),*)=>{[$(($name,&include_bytes!(concat!("../kit/",$name,".json"))[..])),*]}}
    schemas!("tickets", "tokens", "nft", "terms", "accounts")
}

pub fn load(engine: &Engine) -> Result<Modules, String> {
    let mut modules = Modules::new();
    macro_rules! assets {($($name:literal),*)=>{[$(($name,&include_bytes!(concat!("../kit/",$name,".z"))[..])),*]}}
    let files = assets!(
        "transact",
        "auth-any",
        "tickets+1",
        "tickets",
        "tokens",
        "nft",
        "terms",
        "db",
        "accounts",
        "verify-tkt",
        "verify-r1"
    );
    insert(engine, &mut modules, &files, MANIFEST)?;
    Ok(modules)
}

#[cfg(feature = "live")]
pub const LIVE: &str = include_str!("../kit/live.json");

#[cfg(feature = "live")]
pub fn extend(engine: &Engine, modules: &mut Modules) -> Result<(), String> {
    macro_rules! assets {($($name:literal),*)=>{[$(($name,&include_bytes!(concat!("../kit/",$name,".z"))[..])),*]}}
    insert(
        engine,
        modules,
        &assets!("tokens+1", "nft+1", "http", "accounts+1"),
        LIVE,
    )
}

fn insert(
    engine: &Engine,
    modules: &mut Modules,
    files: &[(&str, &[u8])],
    manifest: &str,
) -> Result<(), String> {
    let manifest: Manifest = serde_json::from_str(manifest).map_err(|e| e.to_string())?;
    if files.len() != manifest.services.len() {
        return Err("Incomplete test kit".into());
    }
    for item in manifest.services {
        if let Some(hash) = item.schema {
            let schema = assets_schema()
                .into_iter()
                .find(|(name, _)| *name == item.account)
                .ok_or("Missing action schema")?
                .1;
            if psio::to_hex_lower(sha256(schema)) != hash {
                return Err(format!("{} schema mismatch", item.account));
            }
        }
        let (_, z) = files
            .iter()
            .find(|(n, _)| *n == item.account)
            .ok_or("Unrecognized module")?;
        let data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(z, item.size)
            .map_err(|_| format!("Corrupt {}", item.account))?;
        if data.len() != item.size || psio::to_hex(sha256(&data)).to_lowercase() != item.sha256 {
            return Err(format!("{} code hash mismatch", item.account));
        }
        let id = AccountNumber::from_exact(&item.account)
            .map_err(|e| e.to_string())?
            .value;
        let module = Module::new(engine, expose_memory(&data)?)
            .map_err(|e| format!("{}: {e}", item.account))?;
        if modules.insert(id, module).is_some() {
            return Err("Duplicate service".into());
        }
    }
    Ok(())
}

fn leb(data: &[u8], ptr: &mut usize) -> Result<usize, String> {
    let mut value = 0;
    for shift in (0..32).step_by(7) {
        let b = *data.get(*ptr).ok_or("Truncated module")?;
        *ptr += 1;
        value |= usize::from(b & 127) << shift;
        if b < 128 {
            return Ok(value);
        }
    }
    Err("Bad module length".into())
}
fn put(dst: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        dst.push(n as u8 | 128);
        n >>= 7
    }
    dst.push(n as u8)
}
pub fn expose_memory(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut at = 8;
    while at < data.len() {
        let id = data[at];
        at += 1;
        let len_at = at;
        let len = leb(data, &mut at)?;
        let end = at
            .checked_add(len)
            .filter(|&end| end <= data.len())
            .ok_or("Invalid Wasm section")?;
        if id == 7 {
            let count = leb(data, &mut at)?;
            let entries = at;
            for _ in 0..count {
                let size = leb(data, &mut at)?;
                let name = at;
                at = at
                    .checked_add(size)
                    .filter(|&p| p < end)
                    .ok_or("Bad export")?;
                let kind = data[at];
                at += 1;
                let index = leb(data, &mut at)?;
                if kind == 2 && index == 0 && &data[name..name + size] == b"memory" {
                    return Ok(data.to_vec());
                }
            }
            let mut new = Vec::new();
            put(&mut new, count + 1);
            new.extend_from_slice(&data[entries..end]);
            new.extend_from_slice(b"\x06memory\x02\x00");
            let mut out = data[..len_at].to_vec();
            put(&mut out, new.len());
            out.extend(new);
            out.extend_from_slice(&data[end..]);
            return Ok(out);
        }
        at = end;
    }
    Err("Missing export section".into())
}
