//! The trust anchor is a locally installed checkpoint, never the web origin.
//! A proof of an older event is valid even after an upgrade. Compare the
//! verified release against the independent current-state witness as well.
use crate::{verified_fetch::Fetch, verified_site::Directory};
use base64::{engine::general_purpose::STANDARD, Engine};
use merkle_core::{hex, verify, Receipt};
use psibase::{files_format as files, AccountNumber};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub type Check<T> = Result<T, String>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSite {
    receipt: Receipt,
    files: Vec<(String, String, u64, u64)>,
    empty: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    format: u32,
    authority: String,
    witness: String,
    chain: String,
    height: u32,
    sites: BTreeMap<String, RawSite>,
    codes: BTreeMap<String, Receipt>,
    policy: BTreeMap<String, String>,
    linkage: BTreeMap<String, Value>,
}
pub struct Site {
    pub id: String,
    pub files: Directory,
    pub receipt: Option<Receipt>,
    pub binaries: BTreeMap<String, String>,
}
impl Site {
    // Files authenticates the plain module by CID. ipfs.deploy wraps that
    // module in the chain's deterministic Brotli stream before setCode.
    // Verify both identities, even when several services share a file.
    pub fn verify_service(
        &self,
        id: &str,
        bytes: &[u8],
        hash: impl Fn(&str) -> Option<[u8; 32]>,
    ) -> Check<()> {
        let deployed = std::cell::LazyCell::new(|| psibase::app_deploy::deployed_code_hash(bytes));
        for (account, cid) in &self.binaries {
            if cid == id {
                check(
                    hash(account) == Some(*deployed),
                    "Unsigned or mismatched service code",
                )?;
            }
        }
        Ok(())
    }
}
pub const CORE: [&str; 4] = ["home", "supervisor", "vault", "common-api"];
pub struct Catalog {
    pub chain: String,
    pub root: String,
    pub witness: String,
    pub sites: BTreeMap<String, Site>,
    pub codes: BTreeMap<String, Receipt>,
    pub policy: HashMap<String, Vec<u8>>,
    pub linkage: BTreeMap<String, Value>,
    pub fingerprint: String,
    height: u32,
    mark: Mutex<u32>,
    mark_path: PathBuf,
}

fn check(condition: bool, msg: &str) -> Check<()> {
    if condition {
        Ok(())
    } else {
        Err(msg.into())
    }
}
fn receipt(r: &Receipt, chain: &str, height: u32, account: &str, emitter: &str) -> Check<[u8; 32]> {
    let key = AccountNumber::from_exact(account)
        .map_err(|_| "Invalid checkpoint account")?
        .value
        .to_le_bytes();
    check(
        r.chain == chain && r.block.number <= height && r.block.number >= 2,
        "Receipt is outside this checkpoint",
    )?;
    let p = verify(r).map_err(|e| format!("Invalid Merkle receipt for {account}: {e:?}"))?;
    let v = &p.leaf.value;
    check(
        r.leaf.emitter == emitter
            && p.leaf.key == key
            && v.len() == if emitter == "ipfs" { 40 } else { 42 }
            && v[..8] == key,
        "Wrong event or account",
    )?;
    Ok(v[8..40].try_into().unwrap())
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
fn site(account: &str, s: RawSite, chain: &str, height: u32) -> Check<Site> {
    let digest = receipt(&s.receipt, chain, height, account, "ipfs")?;
    let mut links = Vec::new();
    let mut map = Directory::new();
    let mut binaries = BTreeMap::new();
    for (path, id, len, tsize) in s.files {
        let cid = files::Cid::parse(&id).ok_or("Invalid file link")?;
        check(
            cid.to_string() == id
                && path.starts_with('/')
                && path.len() < 8192
                && len <= tsize
                && tsize <= 1 << 40,
            "Invalid file metadata",
        )?;
        check(
            map.insert(path.clone(), (id.clone(), len)).is_none(),
            "Duplicate file",
        )?;
        if let Some(name) = service_owner(account, &path) {
            check(
                binaries.insert(name, id).is_none(),
                "Duplicate service file",
            )?;
        }
        links.push((path, cid, tsize));
    }
    let folders = files::build_folders(&links, &s.empty)?;
    let root = folders.last().ok_or("Missing root")?.cid;
    check(
        root.digest == digest && digest != [0; 32],
        "Directory differs from its SiteSet event",
    )?;
    Ok(Site {
        id: root.to_string(),
        files: map,
        receipt: Some(s.receipt),
        binaries,
    })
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
#[test]
fn matches_deployment_targets() {
    for (path, want) in [
        ("service", "game"),
        ("query", "game+1"),
        ("index1", "game+2"),
        ("index252", "game+253"),
        ("validate", "game+255"),
        ("extra", "extra"),
    ] {
        assert_eq!(
            service_owner("game", &format!("/server/{path}.wasm")).as_deref(),
            Some(want)
        );
    }
    assert!(service_owner("game", "/server/nodelocal.wasm").is_none());
    assert!(service_owner("game", "/client/client-plugin.wasm").is_none());
}

impl Catalog {
    #[cfg(test)]
    pub fn load(authority: &str, dir: &Path) -> Check<Self> {
        Self::parse(authority, dir, &Self::read(authority)?)
    }
    pub fn read(authority: &str) -> Check<Vec<u8>> {
        let path = if let Some(path) = std::env::var_os("PSIDE_TRUSTED_CHECKPOINT") {
            let path = PathBuf::from(path);
            check(path.is_absolute(), "Use an absolute checkpoint path")?;
            path
        } else {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            exe.parent()
                .and_then(Path::parent)
                .ok_or("Missing application resources")?
                .join("Resources/verified")
                .join(format!("{}.json", authority.replace(':', "_")))
        };
        let bytes=fs::read(&path).map_err(|_|format!("No trusted deployment checkpoint for {authority}. Install a checkpoint from the network operator before opening this network."))?;
        Ok(bytes)
    }
    pub fn parse(authority: &str, dir: &Path, bytes: &[u8]) -> Check<Self> {
        check(bytes.len() <= 32 * 1024 * 1024, "Checkpoint is too large")?;
        let raw: Profile =
            serde_json::from_slice(bytes).map_err(|e| format!("Invalid checkpoint: {e}"))?;
        check(
            raw.format == 1
                && raw.authority == authority
                && raw.chain.len() == 64
                && raw.chain.bytes().all(|b| b.is_ascii_hexdigit()),
            "Wrong network checkpoint",
        )?;
        check(
            raw.witness.starts_with("unix:")
                || raw
                    .witness
                    .strip_prefix("https://")
                    .is_some_and(|h| h != authority && !h.is_empty()),
            "Use an independent witness",
        )?;
        let mut sites = BTreeMap::new();
        for (app, row) in raw.sites {
            sites.insert(
                app.clone(),
                site(&app, row, &raw.chain, raw.height).map_err(|e| format!("{app}: {e}"))?,
            );
        }
        check(
            CORE.iter().all(|k| sites.contains_key(*k)),
            "Missing a trusted system app",
        )?;
        for (account, r) in &raw.codes {
            receipt(r, &raw.chain, raw.height, account, "setcode")?;
        }
        for site in sites.values() {
            for name in site.binaries.keys() {
                check(
                    raw.codes.contains_key(name),
                    &format!("Missing CodeSet for {name}"),
                )?;
            }
        }
        let mut policy = HashMap::new();
        for (id, data) in raw.policy {
            let data = STANDARD.decode(data).map_err(|_| "Invalid policy data")?;
            blob(&id, &data)?;
            policy.insert(id, data);
        }
        // A change of trust profile must never reuse an old service worker,
        // IndexedDB key or cache. Never share unverified Home’s store.
        // Scope the browser cache to the deployed code. Reissuing exactly the
        // same deployment at a later block should not erase account state.
        let mut manifest = Vec::new();
        for (name, s) in &sites {
            manifest.extend_from_slice(format!("{name}={}\n", s.id).as_bytes())
        }
        for (name, r) in &raw.codes {
            manifest.extend_from_slice(format!("{name}={}\n", r.leaf.value).as_bytes())
        }
        manifest.extend(serde_json::to_vec(&raw.linkage).map_err(|_| "Invalid linkage")?);
        let fingerprint = hex(&files::sha256(&manifest));
        let root = format!(
            "v{}.pside.test",
            &hex(&files::sha256(
                format!("{authority}/{}", raw.chain).as_bytes()
            ))[..22]
        );
        let mark_path = dir.join(format!("verified-{}.height", raw.chain));
        let floor = match fs::read_to_string(&mark_path) {
            Ok(s) => s
                .trim()
                .parse::<u32>()
                .map_err(|_| "Invalid saved checkpoint")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e.to_string()),
        };
        check(raw.height >= floor, "Deployment checkpoint rollback")?;
        Ok(Self {
            chain: raw.chain,
            root,
            witness: raw.witness,
            sites,
            codes: raw.codes,
            policy,
            linkage: raw.linkage,
            fingerprint,
            height: raw.height,
            mark: Mutex::new(0),
            mark_path,
        })
    }

    pub fn service_file(&self, site: &Site, id: &str, bytes: &[u8]) -> Check<()> {
        site.verify_service(id, bytes, |name| {
            files::digest_of_hex(self.codes.get(name)?.leaf.value.get(16..80)?)
        })
    }
    // No request for code, including a hit in the settings cache, may rely on
    // the serving origin's answer to "what is current?".
    pub fn live(&self, fetch: &Fetch, names: &[&str], startup: bool) -> Check<()> {
        let local = self.witness.starts_with("unix:");
        let mut want = BTreeMap::new();
        let mut query = String::from("{identity{chain irreversible}");
        for &a in names {
            if let Some(site) = self.sites.get(a) {
                want.insert(
                    ("ipfs", a),
                    site.receipt.as_ref().ok_or("Missing site receipt")?,
                );
            }
            for (service, r) in &self.codes {
                if service.split('+').next() == Some(a)
                    || self
                        .sites
                        .get(a)
                        .is_some_and(|s| s.binaries.contains_key(service))
                {
                    want.insert(("setcode", service.as_str()), r);
                }
            }
        }

        let want = want.into_iter().collect::<Vec<_>>();
        if !local {
            for (i, (_, r)) in want.iter().enumerate() {
                query.push_str(&format!(
                    " p{i}:proof(emitter:\"{}\",key:\"{}\")",
                    r.leaf.emitter, r.leaf.key
                ));
            }
        }
        query.push('}');
        let floor = *self.mark.lock().map_err(|_| "Witness unavailable")?;
        let observed = fetch.witness("merkle", &query)?;
        let identity = &observed["identity"];
        let height = identity["irreversible"]
            .as_u64()
            .and_then(|x| x.try_into().ok())
            .ok_or("Missing irreversible height")?;
        self.height_check(&identity["chain"], height, floor)?;
        if local {
            // The trusted observer can look up the actual current rows. This
            // remains usable after the node prunes the historical event rows.
            for group in want.chunks(24) {
                for service in ["ipfs", "setcode"] {
                    let mut q = String::from("{");
                    let mut expected = Vec::new();
                    for (i, ((kind, name), r)) in group.iter().enumerate() {
                        if *kind != service {
                            continue;
                        }
                        let field = if service == "ipfs" {
                            format!("p{i}:resolve(account:\"{name}\",folder:\"\",path:\"/site\"){{handle}}")
                        } else {
                            format!("p{i}:code(account:\"{name}\"){{codeHash vmType vmVersion}}")
                        };
                        q.push_str(&field);
                        q.push(' ');
                        expected.push((i, r, name));
                    }
                    if expected.is_empty() {
                        continue;
                    }
                    q.push('}');
                    let values = fetch.witness(service, &q)?;
                    for (i, r, name) in expected {
                        match_row(r, &values[format!("p{i}")])
                            .map_err(|e| format!("{name}: {e}"))?;
                    }
                }
            }
        } else {
            for (i, (_, expected)) in want.iter().enumerate() {
                let value = observed[format!("p{i}")]
                    .as_str()
                    .ok_or("Missing latest receipt")?;
                let got: Receipt =
                    serde_json::from_str(value).map_err(|_| "Malformed latest receipt")?;
                check(got == **expected, "Witness reports a different deployment")?;
            }
        }
        if startup {
            let tmp = self
                .mark_path
                .with_extension(format!("{}.tmp", std::process::id()));
            fs::write(&tmp, self.height.to_string())
                .and_then(|_| fs::rename(tmp, &self.mark_path))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn height_check(&self, chain: &Value, height: u32, floor: u32) -> Check<()> {
        let mut mark = self
            .mark
            .lock()
            .map_err(|_| "Could not check irreversible height")?;
        check(
            chain.as_str() == Some(&self.chain) && height >= self.height && height >= floor,
            "Wrong chain or old witness",
        )?;
        *mark = height.max(*mark);
        Ok(())
    }
}

fn match_row(r: &Receipt, row: &Value) -> Check<()> {
    let v = merkle_core::unhex(&r.leaf.value).ok_or("Invalid receipt")?;
    let ok = if r.leaf.emitter == "ipfs" {
        let digest: [u8; 32] = v[8..40].try_into().unwrap();
        row["handle"] == files::Cid::node(digest).to_string()
    } else {
        row["codeHash"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(&hex(&v[8..40])))
            && row["vmType"] == v[40]
            && row["vmVersion"] == v[41]
    };
    check(
        ok,
        "Deployment changed. Refresh the trusted checkpoint before continuing.",
    )
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn file_ids_are_plain_and_every_served_module_matches_stored_code() {
        for size in [8, 65_536, 65_537, files::CHUNK + 7] {
            let mut module = vec![7; size];
            module[..8].copy_from_slice(b"\0asm\x01\0\0\0");
            let chunks: Vec<_> = module
                .chunks(files::CHUNK)
                .map(|b| (files::sha256(b), b.len() as u32))
                .collect();
            let cid = files::file_link(&chunks).0.to_string();
            let site = Site {
                id: String::new(),
                files: Directory::new(),
                receipt: None,
                binaries: [("game".into(), cid.clone()), ("game+1".into(), cid.clone())].into(),
            };
            let hash = files::sha256(&psibase::code_not_compressed(&module));
            let raw = files::sha256(&module);
            blob(&cid, &module).unwrap();
            site.verify_service(&cid, &module, |_| Some(hash)).unwrap();
            assert!(site.verify_service(&cid, &module, |_| Some(raw)).is_err());
            assert!(site
                .verify_service(&cid, &module, |a| (a == "game").then_some(hash))
                .is_err());
            site.verify_service("unrelated", &module, |_| panic!())
                .unwrap();
            module[size - 1] ^= 1;
            assert!(blob(&cid, &module).is_err());
            assert!(site.verify_service(&cid, &module, |_| Some(hash)).is_err());
        }
    }
    #[test]
    #[ignore = "requires an independently provisioned checkpoint and live witness"]
    fn live_checkpoint() {
        let dir = std::env::temp_dir().join(format!("pside-audit-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let start = std::time::Instant::now();
        let profile = Catalog::load(&authority, &dir).unwrap();
        let parsed = start.elapsed();
        let f = Fetch::new(&authority, &profile.root, &profile.witness).unwrap();
        let mut names = profile.sites.keys().map(String::as_str).collect::<Vec<_>>();
        names.extend(profile.codes.keys().map(String::as_str));
        profile.live(&f, &names, true).unwrap();
        eprintln!(
            "{} sites {} services: {:?} offline, {:?} total",
            profile.sites.len(),
            profile.codes.len(),
            parsed,
            start.elapsed()
        );
        for (label, wanted) in [("core", &CORE[..]), ("all", &names[..])] {
            let mut ms = Vec::new();
            for _ in 0..11 {
                let clock = std::time::Instant::now();
                profile.live(&f, wanted, false).unwrap();
                ms.push(clock.elapsed());
            }
            ms.sort_unstable();
            eprintln!("{label} witness median {:?} max {:?}", ms[5], ms[10]);
        }
        assert!(profile
            .height_check(&Value::String("00".repeat(32)), u32::MAX, 0)
            .is_err());
        assert!(profile
            .height_check(&Value::String(profile.chain.clone()), profile.height - 1, 0)
            .is_err());
        fs::write(&profile.mark_path, (profile.height + 1).to_string()).unwrap();
        assert!(
            matches!(Catalog::load(&authority,&dir),Err(s) if s=="Deployment checkpoint rollback")
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod fixtures {
    use super::*;
    #[test]
    #[ignore = "requires captured UnixFS objects in PSIDE_REPLAY_FIXTURES/assets"]
    fn all_assets() {
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let fixture = PathBuf::from(std::env::var_os("PSIDE_REPLAY_FIXTURES").unwrap());
        let profile = Catalog::load(&authority, &fixture).unwrap();
        let mut count = 0;
        let mut size = 0;
        for site in profile.sites.values() {
            for (id, len) in site.files.values() {
                let bytes = fs::read(fixture.join("assets").join(id)).unwrap();
                assert_eq!(bytes.len() as u64, *len);
                blob(id, &bytes).unwrap();
                profile.service_file(site, id, &bytes).unwrap();
                count += 1;
                size += len;
            }
        }
        eprintln!("{} sites {count} paths {size} bytes", profile.sites.len());
    }
    #[test]
    fn empty_raw_and_chunked() {
        for bytes in [vec![], vec![5; 10], vec![7; files::CHUNK + 1]] {
            let list = if bytes.is_empty() {
                vec![(files::sha256(&[]), 0)]
            } else {
                bytes
                    .chunks(files::CHUNK)
                    .map(|s| (files::sha256(s), s.len() as u32))
                    .collect()
            };
            let id = files::file_link(&list).0.to_string();
            assert!(blob(&id, &bytes).is_ok());
            let mut modified = bytes;
            modified.push(1);
            assert!(blob(&id, &modified).is_err());
        }
    }
}
