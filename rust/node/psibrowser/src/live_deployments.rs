//! On-demand authenticated deployments. A signed enrollment contains one
//! chain-specific producer and consensus pin. No site list or event history.
//! A proof can be reused across headers only while the root is unchanged.
use crate::{
    deployment_wire::Envelope,
    deployments::{Check, Site},
    signed_deployments::{self as signed, Checkpoint, Pin},
    verified::Pages,
    verified_fetch::Fetch,
    verified_folder,
};
use psibase::{deployments::Deployment, files_format as files, AccountNumber, Checksum256 as Hash};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enrollment {
    format: u32,
    authority: String,
    chain: String,
    consensus: String,
    #[serde(default)]
    linkage: BTreeMap<String, Value>,
    header: String,
    signature: String,
}

fn now() -> Check<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Incorrect clock")?
        .as_secs())
}
fn bytes(s: &str) -> Check<Vec<u8>> {
    files::unhex(s).ok_or_else(|| "Invalid evidence encoding".into())
}
fn digest(s: &str) -> Check<Hash> {
    files::digest_of_hex(s).ok_or_else(|| "Invalid chain ID".into())
}
fn account(s: &str) -> Check<AccountNumber> {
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

struct State {
    head: Checkpoint,
    checked: Option<Instant>,
    // Only the verified claims at this header's root. Drop on any root change.
    claims: BTreeMap<String, Deployment>,
    // Running documents keep a consistent release. Change requires a reopen.
    active: BTreeMap<String, Deployment>,
    packages: BTreeMap<String, Arc<Package>>,
}
struct Package {
    site: Site,
    policy: HashMap<String, Vec<u8>>,
}
pub struct Live {
    pub root: String,
    pub fingerprint: String,
    chain: String,
    pin: Pin,
    store: PathBuf,
    _guard: fs::File,
    state: Mutex<State>,
    linkage: BTreeMap<String, Value>,
}
pub struct Page<'a> {
    owner: &'a Live,
    loaded: Option<(String, Arc<Package>)>,
    codes: BTreeMap<String, Hash>,
}
impl Pages for Page<'_> {
    fn root(&self) -> &str {
        &self.owner.root
    }
    fn chain(&self) -> &str {
        &self.owner.chain
    }
    fn linkage(&self, app: &str) -> Option<&Value> {
        self.owner.linkage.get(app)
    }
    fn site(&self, app: &str) -> Option<&Site> {
        self.loaded
            .as_ref()
            .filter(|(n, _)| n == app)
            .map(|(_, p)| &p.site)
    }
    fn policy(&self, id: &str) -> Option<&Vec<u8>> {
        self.loaded.as_ref()?.1.policy.get(id)
    }
    fn service_file(&self, site: &Site, id: &str, body: &[u8]) -> Check<()> {
        for (account, cid) in &site.binaries {
            if cid == id && self.codes.get(account) != Some(&files::sha256(body)) {
                return Err("Unsigned or mismatched service code".into());
            }
        }
        Ok(())
    }
}
impl Live {
    pub fn open(authority: &str, dir: &Path, data: &[u8]) -> Check<Self> {
        if data.len() > 1024 * 1024 {
            return Err("Oversized producer enrollment".into());
        }
        let p: Enrollment =
            serde_json::from_slice(data).map_err(|_| "Invalid producer enrollment")?;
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
        let root = format!("v{}.pside.test", &fingerprint[..22]);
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
        Ok(Self {
            chain: p.chain,
            pin,
            root,
            fingerprint,
            store,
            _guard: guard,
            linkage: p.linkage,
            state: Mutex::new(State {
                head,
                checked: None,
                claims: BTreeMap::new(),
                active: BTreeMap::new(),
                packages: BTreeMap::new(),
            }),
        })
    }
    fn obtain(&self, s: &mut State, f: &Fetch, name: Option<&str>) -> Check<()> {
        let target = match name {
            Some(a) => {
                account(a)?;
                format!("/native/deployments/{a}")
            }
            None => "/native/deployments".to_owned(),
        };
        let start = Instant::now();
        self.accept(s, name, &f.evidence("", &target)?)?;
        s.checked = Some(start);
        Ok(())
    }
    fn accept(&self, s: &mut State, name: Option<&str>, raw: &[u8]) -> Check<()> {
        let r =
            psibase::exact_pssz::<Envelope>(raw).map_err(|_| "Malformed deployment response")?;
        if r.proof.is_some() != name.is_some() {
            return Err("Unexpected deployment response".into());
        }
        let next = signed::verify_current(
            &self.pin,
            &r.chain,
            &r.header,
            &r.signature,
            Some(&s.head),
            now()?,
        )?;
        let verified = if let Some(a) = name {
            let proof = r.proof.ok_or("Missing deployment proof")?.into_proof();
            if !proof.verify(account(a)?.value, &next.root) {
                return Err(format!("Invalid deployment proof for {a}"));
            }
            Some((a, proof.deployment))
        } else {
            None
        };
        if s.head != next {
            let temp = self
                .store
                .with_extension(format!("{}.tmp", std::process::id()));
            fs::write(
                &temp,
                serde_json::to_vec(&next).map_err(|_| "Cannot encode checkpoint")?,
            )
            .and_then(|_| fs::rename(temp, &self.store))
            .map_err(|e| e.to_string())?;
            if s.head.root != next.root {
                s.claims.clear()
            }
            s.head = next;
        }
        if let Some((a, d)) = verified {
            if s.active.get(a).is_some_and(|before| *before != d) {
                return Err(format!(
                    "{a} changed. Reopen the network to switch releases."
                ));
            }
            s.claims.insert(a.into(), d);
        }
        Ok(())
    }
    fn authorize(&self, s: &mut State, f: &Fetch, names: &[&str], since: Instant) -> Check<()> {
        // Optimistically reuse proofs until the authenticated root changes.
        // If a deployment races the batch, restart instead of mixing roots.
        // Parallel requests may share a check that began after their own
        // barrier. A previous navigation or pre-download check cannot qualify.
        if s.checked.is_none_or(|t| t < since) {
            self.obtain(s, f, None)?;
        }
        for _ in 0..4 {
            for &a in names {
                if !s.claims.contains_key(a) {
                    self.obtain(s, f, Some(a))?
                }
            }
            if names.iter().all(|a| s.claims.contains_key(*a)) {
                for &a in names {
                    s.active.insert(a.into(), s.claims[a]);
                }
                return Ok(());
            }
        }
        Err("Deployment root changed while loading proofs".into())
    }
    pub fn head_stamp(&self) -> Check<(String, String)> {
        let s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        Ok((s.head.number.to_string(), files::hex(&s.head.id)))
    }
    pub fn confirm(&self, f: &Fetch, names: &[&str]) -> Check<()> {
        let since = Instant::now();
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        self.authorize(&mut s, f, names, since)
    }
    // A data request can originate in a running document without fetching
    // another file. Recheck its release and all server modules already loaded
    // for it. Supervisor forwards transactions on behalf of the running apps.
    pub fn participants(&self, app: &str, submitting: bool) -> Check<Vec<String>> {
        let s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        if submitting {
            return Ok(s.active.keys().cloned().collect());
        }
        let mut checks = Vec::new();
        if s.active.contains_key(app) {
            checks.push(app.to_owned());
        }
        if let Some(package) = s.packages.get(app) {
            checks.extend(package.site.binaries.keys().cloned());
        }
        Ok(checks)
    }
    pub fn page<'a>(&'a self, f: &Fetch, names: &[&str], owner: Option<&str>) -> Check<Page<'a>> {
        let since = Instant::now();
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        self.authorize(&mut s, f, names, since)?;
        let mut page = Page {
            owner: self,
            loaded: None,
            codes: BTreeMap::new(),
        };
        if let Some(a) = owner {
            if !s.packages.contains_key(a) {
                let root = s.claims.get(a).ok_or("Missing account proof")?.site;
                let (files, policy) = verified_folder::load(root, |path| f.evidence("ipfs", path))?;
                let mut binaries = BTreeMap::new();
                for (path, (id, _)) in &files {
                    if let Some(name) = crate::deployments::service_owner(a, path) {
                        account(&name)?;
                        if binaries.insert(name, id.clone()).is_some() || binaries.len() > 256 {
                            return Err("Invalid service bundle".into());
                        }
                    }
                }
                let site = Site {
                    id: files::Cid::node(root).to_string(),
                    files,
                    receipt: None,
                    binaries,
                };
                s.packages
                    .insert(a.to_string(), Arc::new(Package { site, policy }));
            }
            let p = s.packages[a].clone();
            let mut entries = names.to_vec();
            entries.extend(p.site.binaries.keys().map(String::as_str));
            if !p.site.binaries.is_empty() {
                self.authorize(&mut s, f, &entries, since)?
            }
            for key in p.site.binaries.keys() {
                page.codes.insert(key.clone(), s.claims[key].code);
            }
            page.loaded = Some((a.into(), p));
        }
        Ok(page)
    }
    pub fn finish(&self, f: &Fetch, page: &Page, names: &[&str]) -> Check<()> {
        let mut all = names.to_vec();
        all.extend(page.codes.keys().map(String::as_str));
        self.confirm(f, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deployments::CORE;

    #[test]
    #[ignore = "requires an enrolled signed chain, served from its matching HTTPS authority"]
    fn signed_chain_receipts() {
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let dir = std::env::temp_dir().join(format!("pside-signed-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let profile = crate::deployments::Catalog::read(&authority).unwrap();
        let live = Live::open(&authority, &dir, &profile).unwrap();
        assert!(Live::open(&authority, &dir, &profile).is_err());
        let f = Fetch::new(&authority, &live.root, "signed:").unwrap();
        live.confirm(&f, &CORE).unwrap();
        let mut s = live.state.lock().unwrap();
        assert_eq!(s.claims.len(), CORE.len());
        assert!(s.packages.is_empty());
        for name in CORE {
            let raw = f
                .evidence("", &format!("/native/deployments/{name}"))
                .unwrap();
            let envelope = psibase::exact_pssz::<Envelope>(&raw).unwrap();
            let original = s.head;
            for change in 0..5 {
                let mut modified = envelope.clone();
                let proof = modified.proof.as_mut().unwrap();
                match change {
                    0 => modified.signature[0] ^= 1,
                    1 => modified.header[10] ^= 1,
                    2 => proof.site[0] ^= 1,
                    3 => proof.mask ^= 1,
                    _ => modified.chain[2] ^= 1,
                }
                assert!(live
                    .accept(&mut s, Some(name), &psibase::psio::to_pssz(&modified))
                    .is_err());
                assert_eq!(original, s.head);
            }
            assert!(live.accept(&mut s, Some("unrelated"), &raw).is_err());
            assert!(live.accept(&mut s, None, &raw).is_err());
            assert!(live
                .accept(&mut s, Some(name), &raw[..raw.len() - 1])
                .is_err());
            assert_eq!(original, s.head);
            live.accept(&mut s, Some(name), &raw).unwrap();
        }
        let saved = s.head;
        drop(s);
        drop(live);
        let reopened = Live::open(&authority, &dir, &profile).unwrap();
        let mut s = reopened.state.lock().unwrap();
        assert_eq!(saved, s.head);
        let p: Enrollment = serde_json::from_slice(&profile).unwrap();
        let earlier = Envelope {
            chain: saved.chain,
            header: bytes(&p.header).unwrap(),
            signature: bytes(&p.signature).unwrap(),
            proof: None,
        };
        if psibase::BlockInfo::from_packed(&earlier.header)
            .unwrap()
            .header
            .blockNum
            < saved.number
        {
            assert!(reopened
                .accept(&mut s, None, &psibase::psio::to_pssz(&earlier))
                .is_err());
        }
        drop(s);
        drop(reopened);
        fs::remove_dir_all(dir).unwrap();
    }
}
