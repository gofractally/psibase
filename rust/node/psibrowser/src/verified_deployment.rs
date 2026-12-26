//! Trusted format-2 enrollment, deployment evidence and package identity.
//! Shared by the PsiBrowser and clpsi transports. No network or UI calls.
use super::{
    deployment_wire::Envelope,
    signed_deployments::{self as signed, Checkpoint, Pin},
};
use psibase::{deployments::Deployment, files_format as files, AccountNumber, Checksum256 as Hash};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

type Check<T> = Result<T, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    format: u32,
    authority: String,
    chain: String,
    consensus: String,
    #[serde(default)]
    linkage: BTreeMap<String, Value>,
    pub header: String,
    pub signature: String,
}

pub fn now() -> Check<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Incorrect clock")?
        .as_secs())
}
pub fn bytes(s: &str) -> Check<Vec<u8>> {
    files::unhex(s).ok_or_else(|| "Invalid evidence encoding".into())
}
pub fn digest(s: &str) -> Check<Hash> {
    files::digest_of_hex(s).ok_or_else(|| "Invalid chain ID".into())
}
pub fn account(s: &str) -> Check<AccountNumber> {
    if s.len() > 28
        || !s.starts_with(|c: char| c.is_ascii_lowercase())
        || !s
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'+'))
    {
        return Err("Invalid deployment account".into());
    }
    AccountNumber::from_exact(s).map_err(|_| "Invalid deployment account".into())
}

pub struct Trust {
    pub chain: String,
    pub fingerprint: String,
    pub pin: Pin,
    pub store: PathBuf,
    pub guard: fs::File,
    pub head: Checkpoint,
    pub linkage: BTreeMap<String, Value>,
}

pub fn open(authority: &str, dir: &Path, data: &[u8]) -> Check<Trust> {
    if data.len() > 1024 * 1024 {
        return Err("Oversized producer enrollment".into());
    }
    let p: Enrollment = serde_json::from_slice(data).map_err(|_| "Invalid producer enrollment")?;
    if p.format != 2 || p.authority != authority {
        return Err("Wrong deployment enrollment".into());
    }
    let chain = digest(&p.chain)?;
    let consensus = psibase::exact_pssz::<psibase::JointConsensus>(&bytes(&p.consensus)?)
        .map_err(|_| "Invalid consensus pin")?;
    let pin = Pin::from_consensus(chain, &consensus)?;
    let fingerprint = files::hex(&files::sha256(
        format!("signed/{authority}/{}/{}", p.chain, p.consensus).as_bytes(),
    ));
    let store = dir.join(format!("signed-{fingerprint}.json"));
    let header = bytes(&p.header)?;
    let block =
        psibase::BlockInfo::from_packed(&header).map_err(|_| "Malformed enrollment header")?;
    // An installer may be old. Verify its signature at the block's time,
    // then require a live signed head against wall time before any use.
    let anchor = signed::verify(
        &pin,
        &chain,
        &header,
        &bytes(&p.signature)?,
        None,
        u64::from(block.header.time.ticks()),
    )?;
    // The high-water mark is monotonic even when the same profile is
    // opened from separate processes. Only one writer can own it.
    let guard = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.with_extension("lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Network verification profile is already open")?;
    let head = match fs::read(&store) {
        Ok(data) => {
            let h: Checkpoint =
                serde_json::from_slice(&data).map_err(|_| "Corrupt deployment checkpoint")?;
            if h.chain != chain || h.number == anchor.number && h != anchor {
                return Err("Conflicting enrollment".into());
            }
            if h.number > anchor.number {
                h
            } else {
                anchor
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => anchor,
        Err(e) => return Err(e.to_string()),
    };
    Ok(Trust {
        chain: p.chain,
        fingerprint,
        pin,
        store,
        guard,
        head,
        linkage: p.linkage,
    })
}

pub fn persist(store: &Path, head: &mut Checkpoint, next: Checkpoint) -> Check<()> {
    if *head == next {
        return Ok(());
    }
    let temp = store.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(
        &temp,
        serde_json::to_vec(&next).map_err(|_| "Cannot encode checkpoint")?,
    )
    .and_then(|_| fs::rename(temp, store))
    .map_err(|e| e.to_string())?;
    *head = next;
    Ok(())
}

/// A receipt is valid only as a whole. Never advance on a malformed proof.
pub fn receipt<'a>(
    pin: &Pin,
    head: &Checkpoint,
    name: Option<&'a str>,
    raw: &[u8],
) -> Check<(Checkpoint, Option<(&'a str, Deployment)>)> {
    let r = psibase::exact_pssz::<Envelope>(raw).map_err(|_| "Malformed deployment response")?;
    if r.proof.is_some() != name.is_some() {
        return Err("Unexpected deployment response".into());
    }
    let next = signed::verify_current(pin, &r.chain, &r.header, &r.signature, Some(head), now()?)?;
    let verified = if let Some(a) = name {
        let proof = r.proof.ok_or("Missing deployment proof")?.into_proof();
        if !proof.verify(account(a)?.value, &next.root) {
            return Err(format!("Invalid deployment proof for {a}"));
        }
        Some((a, proof.deployment))
    } else {
        None
    };
    Ok((next, verified))
}

fn check(condition: bool, msg: &str) -> Check<()> {
    if condition {
        Ok(())
    } else {
        Err(msg.into())
    }
}
pub fn blob(id: &str, bytes: &[u8]) -> Check<()> {
    let chunks = if bytes.is_empty() {
        vec![(files::sha256(&[]), 0)]
    } else {
        bytes
            .chunks(files::CHUNK)
            .map(|s| (files::sha256(s), s.len() as u32))
            .collect()
    };
    check(
        files::file_link(&chunks).0.to_string() == id,
        "File does not match its verified content ID",
    )
}
/// Use the same numbered accounts as the network's app installer. Historical
/// packages can also have a named service. Node-local code is never deployed.
pub(crate) fn service_owner(account: &str, path: &str) -> Option<String> {
    let file = path.strip_prefix('/')?;
    if file == psibase::app_folder::NODE_LOCAL_FILE {
        return None;
    }
    match psibase::app_folder::code_sub(file) {
        Some(0) => Some(account.to_owned()),
        Some(n) => Some(format!("{account}+{n}")),
        None => Some(
            file.strip_prefix("server/")?
                .strip_suffix(".wasm")?
                .to_owned(),
        ),
    }
}

// Files authenticates the plain module by CID. ipfs.deploy wraps that
// module in the chain's deterministic Brotli stream before setCode.
pub fn verify_service(
    binaries: &BTreeMap<String, String>,
    id: &str,
    bytes: &[u8],
    hash: impl Fn(&str) -> Option<[u8; 32]>,
) -> Check<()> {
    let deployed = std::cell::LazyCell::new(|| psibase::app_deploy::deployed_code_hash(bytes));
    for (account, cid) in binaries {
        if cid == id {
            check(
                hash(account) == Some(*deployed),
                "Unsigned or mismatched service code",
            )?;
        }
    }
    Ok(())
}
