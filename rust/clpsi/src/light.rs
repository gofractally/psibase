//! Signed deployment verification for the terminal host.
//!
//! The operator enrolls a chain-specific single-producer pin out of band,
//! just as in PsiBrowser. Each load and privileged operation consults a fresh
//! signed summary rather than relying on a WebKit window's stream. This
//! authenticates deployments, not the contents of arbitrary API replies.
use crate::{
    apps::{PLUGIN_FILE, VIEW_FILE},
    node::{LocalhostResolver, Node},
};
use anyhow::{bail, ensure, Context, Result};
use psibase::{deployments::Deployment, files_format as files};
use reqwest::{Client, Url};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::Path,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use verified_deployment as evidence;

// Compile the same implementation and its test vectors in both clients.
// Keep network transport, UI policy and installed storage separate.
#[allow(dead_code)]
#[path = "../../node/psinode-http/src/deployment_wire.rs"]
mod deployment_wire;
#[allow(dead_code)]
#[path = "../../node/psibrowser/src/signed_deployments.rs"]
mod signed_deployments;
#[allow(dead_code)]
#[path = "../../node/psibrowser/src/verified_deployment.rs"]
mod verified_deployment;
#[path = "../../node/psibrowser/src/verified_folder.rs"]
mod verified_folder;
#[allow(dead_code)]
#[path = "../../node/psibrowser/src/verified_site.rs"]
mod verified_site;

const MAX_MODULE: usize = 64 << 20;
const MAX_READ: usize = 256 << 20;
const MAX_HEAD_AGE: u64 = 15;
static POLICY: OnceLock<Policy> = OnceLock::new();

struct Policy {
    origin: Url,
    chain: String,
    state: Mutex<Session>,
}

struct Session {
    trust: evidence::Trust,
    // 'claims' are proven at precisely trust.head.root. 'active' describes
    // the immutable deployments admitted into this particular process.
    claims: BTreeMap<String, Deployment>,
    active: BTreeMap<String, Deployment>,
    packages: BTreeMap<String, Arc<verified_site::Directory>>,
    changed: Option<String>,
}

type Check<T> = Result<T, String>;

trait Source {
    fn proof(&mut self, account: Option<&str>) -> Check<Vec<u8>>;
    fn ipfs(&mut self, path: &str, limit: usize) -> Check<Vec<u8>>;
}

// A separate public transport: no wallet, session token, administrative
// headers, transparent content decoding, ambient proxies or redirects.
struct Public {
    root: Url,
    files: Url,
    client: Client,
    rt: tokio::runtime::Runtime,
    remaining: usize,
    deadline: Instant,
}

fn checked_origin(node: &Node) -> Result<()> {
    let host = node.root_host();
    let origin = &node.api;
    ensure!(
        origin.scheme() == "https"
            || (origin.scheme() == "http" && (host == "localhost" || host.ends_with(".localhost"))),
        "Signed deployments require HTTPS or loopback localhost"
    );
    ensure!(
        !host.is_empty()
            && origin.username().is_empty()
            && origin.password().is_none()
            && origin.path() == "/"
            && origin.query().is_none()
            && origin.fragment().is_none(),
        "Use the enrolled network origin without credentials or a path"
    );
    Ok(())
}

impl Public {
    fn new(node: &Node) -> Result<Self> {
        checked_origin(node)?;
        let mut client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .no_gzip()
            .no_deflate()
            .no_zstd()
            .no_brotli()
            .dns_resolver(Arc::new(LocalhostResolver));
        if let Some(ca) = node.authority() {
            for certificate in reqwest::Certificate::from_pem_bundle(ca)? {
                client = client.add_root_certificate(certificate);
            }
        }
        Ok(Self {
            root: node.api.clone(),
            files: node.url("ipfs", "/")?,
            client: client.build()?,
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
            remaining: MAX_READ,
            deadline: Instant::now() + Duration::from_secs(60),
        })
    }

    fn get(&mut self, url: Url, proof: bool, limit: usize) -> Check<Vec<u8>> {
        let timeout = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or("Deployment verification deadline exceeded")?;
        let limit = limit.min(self.remaining);
        let mut request = self
            .client
            .get(url)
            .header("cache-control", "no-store")
            .header("accept-encoding", "identity")
            .timeout(timeout.min(Duration::from_secs(12)));
        if proof {
            request = request.header("accept", deployment_wire::MIME);
        }
        let body = self.rt.block_on(async {
            let mut response = request.send().await.map_err(|e| e.to_string())?;
            if response.status() != 200 {
                return Err(format!(
                    "Deployment evidence unavailable (HTTP {})",
                    response.status()
                ));
            }
            if proof
                && !response.headers().get("content-type").is_some_and(|v| {
                    v.as_bytes()
                        .eq_ignore_ascii_case(deployment_wire::MIME.as_bytes())
                })
            {
                return Err("Expected binary deployment evidence".into());
            }
            if response
                .headers()
                .get_all("content-encoding")
                .iter()
                .any(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"))
            {
                return Err("Unexpected transport encoding on deployment evidence".into());
            }
            if response.content_length().is_some_and(|n| n > limit as u64) {
                return Err("Deployment response exceeds limit".into());
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
                if chunk.len() > limit - body.len() {
                    return Err("Deployment response exceeds limit".into());
                }
                body.extend_from_slice(&chunk);
            }
            Ok(body)
        })?;
        self.remaining -= body.len();
        Ok(body)
    }
}

impl Source for Public {
    fn proof(&mut self, account: Option<&str>) -> Check<Vec<u8>> {
        let mut url = self.root.clone();
        match account {
            None => url.set_path("/native/deployments"),
            Some(name) => {
                evidence::account(name)?;
                url.set_path(&format!("/native/deployments/{name}"));
            }
        }
        self.get(url, true, 256 << 10)
    }
    fn ipfs(&mut self, path: &str, limit: usize) -> Check<Vec<u8>> {
        if !path.starts_with("/ipfs/") || path.contains(['#', '\\']) {
            return Err("Invalid Files evidence path".into());
        }
        let url = self.files.join(path).map_err(|e| e.to_string())?;
        if url.origin() != self.files.origin() || !url.path().starts_with("/ipfs/") {
            return Err("Invalid Files evidence origin".into());
        }
        self.get(url, false, limit)
    }
}

impl Session {
    fn open(authority: &str, dir: &Path, data: &[u8]) -> Check<Self> {
        Ok(Self {
            trust: evidence::open(authority, dir, data)?,
            claims: BTreeMap::new(),
            active: BTreeMap::new(),
            packages: BTreeMap::new(),
            changed: None,
        })
    }

    fn obtain(&mut self, source: &mut impl Source, name: Option<&str>) -> Check<()> {
        if let Some(app) = &self.changed {
            return Err(format!("Deployment of {app} changed. Restart clpsi."));
        }
        let raw = source.proof(name)?;
        let (head, claim) = evidence::receipt(&self.trust.pin, &self.trust.head, name, &raw)?;
        if evidence::now()?.saturating_sub(u64::from(head.time)) > MAX_HEAD_AGE {
            return Err("Delayed deployment head".into());
        }
        let reset = self.trust.head.root != head.root;
        evidence::persist(&self.trust.store, &mut self.trust.head, head)?;
        if reset {
            self.claims.clear();
        }
        if let Some((app, deployment)) = claim {
            if self
                .active
                .get(app)
                .is_some_and(|before| *before != deployment)
            {
                self.changed = Some(app.into());
                return Err(format!("Deployment of {app} changed. Restart clpsi."));
            }
            self.claims.insert(app.into(), deployment);
        }
        Ok(())
    }

    // A proof may race a change of root. Throw away all prior proofs on
    // every such change and re-prove everything active under a single root.
    fn confirm(&mut self, source: &mut impl Source, extra: &[&str]) -> Check<()> {
        self.obtain(source, None)?;
        let mut wanted: BTreeSet<String> = self.active.keys().cloned().collect();
        wanted.extend(extra.iter().map(|name| name.to_string()));
        for _ in 0..4 {
            for name in &wanted {
                if !self.claims.contains_key(name) {
                    self.obtain(source, Some(name))?;
                }
            }
            if wanted.iter().all(|name| self.claims.contains_key(name)) {
                for name in extra {
                    self.active.insert(name.to_string(), self.claims[*name]);
                }
                return Ok(());
            }
        }
        Err("Deployment root changed while reading proofs".into())
    }

    fn package(
        &mut self,
        source: &mut impl Source,
        app: &str,
    ) -> Check<Arc<verified_site::Directory>> {
        self.confirm(source, &[app])?;
        if let Some(files) = self.packages.get(app) {
            return Ok(files.clone());
        }
        let root = self.claims[app].site;
        let (files, _) = verified_folder::load(root, |path| source.ipfs(path, 1 << 20))?;
        let mut binaries = BTreeMap::new();
        let mut targets = BTreeMap::new();
        for (name, (cid, size)) in &files {
            let (plain, br) = name
                .strip_suffix(files::BR_ENDING)
                .map_or((name.as_str(), false), |p| (p, true));
            if let Some(owner) = evidence::service_owner(app, plain) {
                evidence::account(&owner)?;
                if binaries.insert(owner, cid.clone()).is_some() || binaries.len() > 256 {
                    return Err("Invalid service bundle".into());
                }
                if targets
                    .insert(cid, (*size, br))
                    .is_some_and(|old| old != (*size, br))
                {
                    return Err("Conflicting encodings of service module".into());
                }
            }
        }
        // IPFS authenticates the folder, not the server modules the node
        // actually deployed. Check all packaged service hashes independently.
        if !binaries.is_empty() {
            let names = binaries.keys().map(String::as_str).collect::<Vec<_>>();
            self.confirm(source, &names)?;
            for (id, (size, br)) in targets {
                let bytes = read_module(source, id, size, br)?;
                evidence::verify_service(&binaries, id, &bytes, |a| {
                    self.claims.get(a).map(|d| d.code)
                })?;
            }
        }
        let files = Arc::new(files);
        self.packages.insert(app.into(), files.clone());
        Ok(files)
    }

    fn module(&mut self, source: &mut impl Source, app: &str, file: &str) -> Check<Vec<u8>> {
        if !psibase_broker::valid_app(app) || !matches!(file, PLUGIN_FILE | VIEW_FILE) {
            return Err("Invalid app or module path".into());
        }
        let files = self.package(source, app)?;
        let path = format!("/{file}");
        let ((id, size), br) = match (
            files.get(&path),
            files.get(&format!("{path}{}", files::BR_ENDING)),
        ) {
            (Some(item), None) => (item, false),
            (None, Some(item)) => (item, true),
            _ => return Err(format!("No unique verified module for {app}/{file}")),
        };
        let bytes = read_module(source, id, *size, br)?;
        // Do not admit bytes if any dependency changed during the download.
        self.confirm(source, &[])?;
        Ok(bytes)
    }
}

fn read_module(source: &mut impl Source, id: &str, size: u64, br: bool) -> Check<Vec<u8>> {
    if size > MAX_MODULE as u64 {
        return Err("Stored module exceeds 64 MiB".into());
    }
    let stored = source.ipfs(&format!("/ipfs/{id}"), size as usize)?;
    if stored.len() as u64 != size {
        return Err("Incorrect verified module length".into());
    }
    evidence::blob(id, &stored)?;
    let bytes = if br {
        files::compress::decompress(&stored, MAX_MODULE)
            .ok_or("Invalid or oversized Brotli module")?
    } else {
        stored
    };
    if !bytes.starts_with(b"\0asm") {
        return Err("Verified file is not a Wasm module".into());
    }
    Ok(bytes)
}

impl Policy {
    fn run<R: Send>(
        &self,
        node: &Node,
        work: impl FnOnce(&mut Session, &mut Public) -> Check<R> + Send,
    ) -> Result<R> {
        ensure!(
            node.api == self.origin,
            "Node differs from signed deployment enrollment"
        );
        // Callers include Tokio tasks. Keep blocking evidence I/O off the
        // task's runtime and serialize advances against a single checkpoint.
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .name("clpsi-deployments".into())
                .spawn_scoped(s, move || {
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| anyhow::anyhow!("Deployment verifier stopped"))?;
                    let mut source = Public::new(node)?;
                    work(&mut state, &mut source).map_err(anyhow::Error::msg)
                })?
                .join()
                .map_err(|_| anyhow::anyhow!("Deployment verifier stopped"))?
        })
    }
}

/// Return the verified enrollment for explicit persistence without a second path lookup.
pub fn install(enrollment: &Path, node: &Node, dir: &Path) -> Result<Vec<u8>> {
    checked_origin(node)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(enrollment)
        .with_context(|| format!("Opening trusted enrollment {}", enrollment.display()))?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.permissions().mode() & 0o022 == 0,
        "Use a regular enrollment file without group or public write permission"
    );
    let mut bytes = Vec::new();
    file.take((1 << 20) + 1).read_to_end(&mut bytes)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let dir_meta = dir.symlink_metadata()?;
    ensure!(
        dir_meta.is_dir() && dir_meta.permissions().mode() & 0o022 == 0,
        "Use a private deployment profile directory"
    );
    let session = Session::open(&node.root_authority(), dir, &bytes).map_err(anyhow::Error::msg)?;
    let policy = Policy {
        origin: node.api.clone(),
        chain: files::hex(&session.trust.pin.chain),
        state: Mutex::new(session),
    };
    policy.run(node, |s, f| s.confirm(f, &[]))?;
    if POLICY.set(policy).is_err() {
        bail!("A deployment enrollment is already active");
    }
    Ok(bytes)
}

pub fn active() -> bool {
    POLICY.get().is_some()
}
pub fn chain_id() -> Option<&'static str> {
    POLICY.get().map(|p| p.chain.as_str())
}
pub fn fetch(node: &Node, service: &str, file: &str) -> Result<Vec<u8>> {
    POLICY
        .get()
        .context("No active deployment enrollment")?
        .run(node, |s, f| s.module(f, service, file))
}
pub fn confirm(node: &Node) -> Result<()> {
    POLICY
        .get()
        .context("No active deployment enrollment")?
        .run(node, |s, f| s.confirm(f, &[]))
}

/// The supported CFT producer signs a head which commits itself. Rebuild
/// the canonical reference from that block, including index and timestamp.
/// Claim gas parameters remain node data outside the deployment commitment.
fn signing_matches(
    checkpoint: &signed_deployments::Checkpoint,
    head: &psibase::SigningHead,
) -> bool {
    *head
        == psibase::SigningHead::of_chain(
            checkpoint.number,
            &checkpoint.id,
            psibase::TimePointSec::from_ticks(i64::from(checkpoint.time)),
            checkpoint.number,
            head.pair(),
            |_| None,
        )
}

pub fn confirm_signing_head(node: &Node, head: &psibase::SigningHead) -> Result<bool> {
    POLICY
        .get()
        .context("No active deployment enrollment")?
        .run(node, |s, f| {
            s.confirm(f, &[])?;
            Ok(signing_matches(&s.trust.head, head))
        })
}

pub fn head() -> Option<(u32, String)> {
    let head = POLICY.get()?.state.lock().ok()?.trust.head;
    Some((head.number, files::hex(&head.id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use deployment_wire::{Envelope, WireProof};
    use psibase::{psio::to_pssz, BlockHeader, BlockTime};
    use serde_json::json;
    use signed_deployments::tests::Chain;

    const NAME: &str = "example";
    const HOST: &str = "load.localhost";
    const MODULE: &[u8] = b"\0asm\x01\0\0\0";
    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new(label: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("clpsi-evidence-{}-{label}", std::process::id()));
            fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // A real P-256 signature, radix proof, Files folders and Brotli module.
    // The untrusted delivery path can be modified independently of the pin.
    struct Fixture {
        chain: Chain,
        header: BlockHeader,
        profile: Vec<u8>,
        proof: WireProof,
        blobs: BTreeMap<String, Vec<u8>>,
        reads: usize,
        tamper: bool,
    }
    impl Fixture {
        fn new() -> Self {
            let chain = Chain::new();
            let mut header = chain.head();
            header.time = BlockTime::from_ticks(evidence::now().unwrap() as u32 - 4);
            let mut paths = Vec::new();
            let mut blobs = BTreeMap::new();
            for (file, data) in [
                (
                    "/client/client-plugin.wasm.br",
                    files::compress::compress(MODULE, 4),
                ),
                ("/cli/cli.wasm", MODULE.to_vec()),
                ("/server/service.wasm", MODULE.to_vec()),
            ] {
                let cid = files::Cid::of_chunk(&data);
                paths.push((file.to_string(), cid, data.len() as u64));
                blobs.insert(format!("/ipfs/{cid}"), data);
            }
            let folders = files::build_folders(&paths, &[]).unwrap();
            for f in &folders {
                let entries = f
                    .entries
                    .iter()
                    .map(|e| {
                        json!({
                            "name":e.name, "handle":e.cid.to_string(), "size":e.tsize,
                            "kind": if e.kind==files::FILE {"file"}else{"folder"},
                            "encoding": if e.encoding==files::BR {"br"}else{""}
                        })
                    })
                    .collect::<Vec<_>>();
                let page = json!({"id":f.cid.to_string(), "count":entries.len(), "entries":entries, "hasNextPage":false,"endCursor":f.entries.last().unwrap().name});
                blobs.insert(
                    format!("/ipfs/{}?first=200", f.cid),
                    serde_json::to_vec(&page).unwrap(),
                );
            }
            let leaf = Deployment {
                account: evidence::account(NAME).unwrap().value,
                site: folders.last().unwrap().cid.digest,
                code: psibase::app_deploy::deployed_code_hash(MODULE),
                vm: [0, 1],
            };
            let proof = WireProof::from(psibase::deployments::Proof {
                deployment: leaf,
                mask: 0,
                siblings: vec![],
            });
            header.deploymentRoot = Some(leaf.leaf());
            let profile = serde_json::to_vec(&json!({
                "format":2,"authority":HOST,"chain":files::hex(&chain.pin.chain),
                "consensus":files::hex(&to_pssz(&chain.consensus)),
                "header":files::hex(&to_pssz(&header)), "signature":files::hex(&chain.sign(&header))
            }))
            .unwrap();
            Self {
                chain,
                header,
                profile,
                proof,
                blobs,
                reads: 0,
                tamper: false,
            }
        }
        fn change_code(&mut self) {
            self.header.previous = psibase::block_id(&self.header);
            self.header.time = BlockTime::from_ticks(self.header.time.ticks() + 1);
            self.header.blockNum += 1;
            self.header.commitNum += 1;
            self.proof.code = [9; 32];
            self.header.deploymentRoot = Some(self.proof.clone().into_proof().deployment.leaf());
        }
    }
    impl Source for Fixture {
        fn proof(&mut self, name: Option<&str>) -> Check<Vec<u8>> {
            let mut response = Envelope {
                chain: self.chain.pin.chain,
                header: to_pssz(&self.header),
                signature: self.chain.sign(&self.header),
                proof: name.map(|_| self.proof.clone()),
            };
            if self.tamper {
                response.signature[0] ^= 1;
            }
            Ok(to_pssz(&response))
        }
        fn ipfs(&mut self, path: &str, limit: usize) -> Check<Vec<u8>> {
            self.reads += 1;
            let data = self.blobs.get(path).ok_or("Unknown fixture file")?;
            assert!(data.len() <= limit);
            Ok(data.clone())
        }
    }
    #[test]
    fn fresh_proofs_verify_brotli_view_and_deployed_service() {
        let mut f = Fixture::new();
        let dir = Temp::new("both");
        let mut state = Session::open(HOST, &dir.0, &f.profile).unwrap();
        assert!(Session::open(HOST, &dir.0, &f.profile).is_err());
        assert_eq!(state.module(&mut f, NAME, PLUGIN_FILE).unwrap(), MODULE);
        let before = f.reads;
        assert_eq!(state.module(&mut f, NAME, VIEW_FILE).unwrap(), MODULE);
        assert_eq!(f.reads, before + 1);
        f.tamper = true;
        assert!(state.module(&mut f, NAME, VIEW_FILE).is_err());
        assert_eq!(f.reads, before + 1);
        f.tamper = false;
        f.change_code();
        assert!(state.confirm(&mut f, &[]).unwrap_err().contains("changed"));
        assert!(state.module(&mut f, NAME, PLUGIN_FILE).is_err());
        drop(state);
        let mut restarted = Session::open(HOST, &dir.0, &f.profile).unwrap();
        assert_eq!(restarted.trust.head.number, f.header.blockNum);
        assert!(restarted
            .module(&mut f, NAME, PLUGIN_FILE)
            .unwrap_err()
            .contains("mismatched service code"));
    }
    #[test]
    fn cannot_substitute_an_account_proof_or_bytes() {
        let mut f = Fixture::new();
        let dir = Temp::new("tamper");
        assert!(Session::open("different.localhost", &dir.0, &f.profile).is_err());
        let mut state = Session::open(HOST, &dir.0, &f.profile).unwrap();
        assert!(state.module(&mut f, "other", PLUGIN_FILE).is_err());
        assert!(state.module(&mut f, NAME, "../cli/cli.wasm").is_err());
        f.proof.site[0] ^= 1;
        assert!(state.module(&mut f, NAME, PLUGIN_FILE).is_err());
        assert_eq!(f.reads, 0);
        f.proof.site[0] ^= 1;
        let id = files::Cid::of_chunk(&files::compress::compress(MODULE, 4));
        f.blobs.get_mut(&format!("/ipfs/{id}")).unwrap()[0] ^= 1;
        assert!(state
            .module(&mut f, NAME, PLUGIN_FILE)
            .unwrap_err()
            .contains("content ID"));
        f.blobs.get_mut(&format!("/ipfs/{id}")).unwrap()[0] ^= 1;
        assert_eq!(state.module(&mut f, NAME, PLUGIN_FILE).unwrap(), MODULE);
    }
    #[test]
    fn transaction_reference_must_name_the_exclusively_signed_head() {
        let f = Fixture::new();
        let dir = Temp::new("tapos");
        let state = Session::open(HOST, &dir.0, &f.profile).unwrap();
        let c = state.trust.head;
        let head = psibase::SigningHead::of_chain(
            c.number,
            &c.id,
            psibase::TimePointSec::from_ticks(c.time.into()),
            c.number,
            psibase::SigningHead::default().pair(),
            |_| None,
        );
        assert!(signing_matches(&c, &head));
        for field in 0..6 {
            let mut bad = head;
            match field {
                0 => bad.refBlockId[31] ^= 1,
                1 => bad.refBlockIndex ^= 1,
                2 => bad.refBlockNum += 1,
                3 => bad.isFinal = false,
                4 => bad.headNum += 1,
                _ => bad.headTime = psibase::TimePointSec::from_ticks(c.time as i64 + 1),
            }
            assert!(!signing_matches(&c, &bad));
        }
    }
    #[test]
    fn restrict_transport_origin_and_live_freshness() {
        for origin in [
            "http://example.com",
            "https://test@domain.tld",
            "https://domain.tld/private",
            "http://localhost.example.com",
        ] {
            assert!(checked_origin(&Node::new(origin, None, None, false).unwrap()).is_err());
        }
        for origin in ["https://example.com", "http://demo.localhost:8888"] {
            checked_origin(&Node::new(origin, None, None, false).unwrap()).unwrap();
        }
        let mut f = Fixture::new();
        let dir = Temp::new("stale");
        let mut state = Session::open(HOST, &dir.0, &f.profile).unwrap();
        let time = evidence::now().unwrap() as u32 - 30;
        state.trust.head.time = time;
        f.header.time = BlockTime::from_ticks(time);
        state.trust.head.id = psibase::block_id(&f.header);
        assert!(state.confirm(&mut f, &[]).unwrap_err().contains("Delayed"));
    }
    #[test]
    #[ignore = "requires an independently enrolled disposable signed chain and a published app"]
    fn live_signed_app() {
        let node = Node::new(
            &std::env::var("CLPSI_TEST_API").unwrap(),
            None,
            std::env::var("CLPSI_TEST_CA").ok().as_deref(),
            false,
        )
        .unwrap();
        let name = std::env::var("CLPSI_TEST_APP").unwrap();
        let dir = Temp::new("live");
        install(
            Path::new(&std::env::var("CLPSI_TEST_ENROLLMENT").unwrap()),
            &node,
            &dir.0,
        )
        .unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let signing = rt.block_on(node.signing_head()).unwrap();
        eprintln!(
            "Verified TAPOS block {} {}",
            signing.headNum,
            files::hex(&signing.refBlockId)
        );
        let bytes = fetch(&node, &name, PLUGIN_FILE).unwrap();
        confirm(&node).unwrap();
        eprintln!(
            "Verified {name} plugin at {:?}, {} bytes, SHA-256 {}",
            head(),
            bytes.len(),
            files::hex(&files::sha256(&bytes))
        );
    }
}
