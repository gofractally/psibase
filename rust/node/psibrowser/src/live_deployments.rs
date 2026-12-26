//! On-demand authenticated deployments. A signed enrollment contains one
//! chain-specific producer and consensus pin. No site list or event history.
//! A verified two-root update carries unchanged claims forward.
use crate::{
    deployment_wire::{Envelope, Update},
    deployments::{Check, Site},
    signed_deployments::{self as signed, Checkpoint, Pin},
    verified::Pages,
    verified_fetch::{Fetch, Subscription},
    verified_folder,
};
use psibase::{deployments::Deployment, files_format as files, AccountNumber, Checksum256 as Hash};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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

// Only independent GETs run in parallel. The verifier applies their results
// in signed block order and requires all claims under a single final root.
fn parallel<T: Copy + Send, U: Send>(
    items: &[T],
    job: impl Fn(T) -> Check<U> + Sync,
) -> Check<Vec<U>> {
    if let [one] = items {
        return job(*one).map(|v| vec![v]);
    }
    let job = &job;
    let mut out = Vec::with_capacity(items.len());
    for chunk in items.chunks(4) {
        std::thread::scope(|scope| -> Check<()> {
            let mut handles = Vec::new();
            for &item in chunk {
                handles.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || job(item))
                        .map_err(|e| e.to_string())?,
                );
            }
            for handle in handles {
                out.push(handle.join().map_err(|_| "Proof worker stopped")??);
            }
            Ok(())
        })?;
    }
    Ok(out)
}

const STREAM_AGE: u64 = 15;
fn trace() -> bool {
    std::env::var_os("PSIDE_VERIFY_TRACE").is_some()
}

pub enum Notice {
    Review(crate::app_pins::Request),
    Updated(String),
    Online,
    Offline,
    Changed(String),
}
enum Monitor {
    Initial,
    Online(Instant),
    Offline,
    Changed(String),
}
pub struct Watch {
    stop: Arc<AtomicBool>,
    worker: std::thread::JoinHandle<()>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.thread().unpark();
    }
}
impl State {
    fn changed(&mut self, name: &str) -> String {
        self.monitor = Monitor::Changed(name.to_string());
        format!("{name} changed. Reopen the network to switch releases.")
    }
    fn ready(&self) -> Check<()> {
        match &self.monitor {
            Monitor::Changed(a) => Err(format!(
                "{a} changed. Reopen the network to switch releases."
            )),
            Monitor::Initial => Ok(()),
            Monitor::Online(at)
                if at.elapsed() < Duration::from_secs(8)
                    && now()?.saturating_sub(u64::from(self.head.time)) <= STREAM_AGE =>
            {
                Ok(())
            }
            _ => Err("Waiting for fresh signed deployment evidence".into()),
        }
    }
}

struct State {
    head: Checkpoint,
    monitor: Monitor,
    // Claims anchored by direct inclusion or by verified transitions.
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
    pub release: Option<crate::app_pins::Release>,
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
                monitor: Monitor::Initial,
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
        if trace() {
            eprintln!("Deployment lookup {target}");
        }
        self.accept(s, name, &f.evidence("", &target)?)?;
        Ok(())
    }
    fn persist(&self, s: &mut State, next: Checkpoint) -> Check<()> {
        if s.head == next {
            return Ok(());
        }
        let temp = self
            .store
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(
            &temp,
            serde_json::to_vec(&next).map_err(|_| "Cannot encode checkpoint")?,
        )
        .and_then(|_| fs::rename(temp, &self.store))
        .map_err(|e| e.to_string())?;
        s.head = next;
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
        // A first-use lookup may race the socket. If it jumps over a change
        // there is no verified path from our last root: reconcile active apps.
        let reset = s.head.root != next.root;
        self.persist(s, next)?;
        if reset {
            s.claims.clear()
        }
        if let Some((a, d)) = verified {
            if s.active.get(a).is_some_and(|before| *before != d) {
                return Err(s.changed(a));
            }
            s.claims.insert(a.into(), d);
        }
        Ok(())
    }

    fn reconcile(&self, s: &mut State, f: &Fetch, names: &[&str]) -> Check<()> {
        let mut wanted: Vec<String> = s.active.keys().cloned().collect();
        for &a in names {
            if !s.active.contains_key(a) {
                wanted.push(a.to_owned())
            }
        }
        // All participating accounts must have been proven at one root.
        for _ in 0..4 {
            let missing = wanted
                .iter()
                .map(String::as_str)
                .filter(|a| !s.claims.contains_key(*a))
                .collect::<Vec<_>>();
            if let [one] = missing.as_slice() {
                self.obtain(s, f, Some(one))?;
            } else if !missing.is_empty() {
                let start = Instant::now();
                let mut batch = parallel(&missing, |a| {
                    account(a)?;
                    let path = format!("/native/deployments/{a}");
                    if trace() {
                        eprintln!("Deployment lookup {path}");
                    }
                    let raw = f.evidence("", &path)?;
                    // The unsigned sort key is a scheduling hint only. Every
                    // response still goes through accept before use.
                    let msg = psibase::exact_pssz::<Envelope>(&raw)
                        .map_err(|_| "Invalid deployment batch")?;
                    if msg.header.len() > 4096 {
                        return Err("Oversized deployment header".into());
                    }
                    let info = psibase::BlockInfo::from_packed(&msg.header)
                        .map_err(|_| "Invalid deployment header")?;
                    Ok((info.header.blockNum, a, raw))
                })?;
                batch.sort_by_key(|item| item.0);
                for (_, name, raw) in batch {
                    self.accept(s, Some(name), &raw)?;
                }
                if trace() {
                    eprintln!(
                        "Deployment parallel proofs count={} {:?}",
                        missing.len(),
                        start.elapsed()
                    );
                }
            }
            if wanted.iter().all(|a| s.claims.contains_key(a)) {
                for &a in names {
                    s.active.insert(a.to_owned(), s.claims[a]);
                }
                return Ok(());
            }
        }
        Err("Deployment root changed while loading proofs".into())
    }
    fn authorize(&self, s: &mut State, f: &Fetch, names: &[&str]) -> Check<()> {
        s.ready()?;
        if matches!(s.monitor, Monitor::Initial) {
            self.obtain(s, f, None)?;
        }
        if !names
            .iter()
            .all(|a| s.claims.contains_key(*a) && s.active.contains_key(*a))
            || s.claims.len() != s.active.len()
        {
            self.reconcile(s, f, names)?;
        }
        s.ready()
    }

    // Signed heads are the only source of deployment events. A UI message
    // cannot mark anything current, invalidate an account or trigger a fetch.
    fn event(&self, f: &Fetch, raw: &[u8], cursor: Option<&Checkpoint>) -> Check<Checkpoint> {
        let Update {
            head: r,
            before,
            transition,
        } = psibase::exact_pssz::<Update>(raw).map_err(|_| "Malformed deployment update")?;
        if r.proof.is_some() {
            return Err("Unexpected account response in subscription".into());
        }
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        if let Monitor::Changed(a) = &s.monitor {
            return Err(format!("{a} changed"));
        }
        let now = now()?;
        let baseline = cursor.unwrap_or(&s.head);
        let next = signed::verify_current(
            &self.pin,
            &r.chain,
            &r.header,
            &r.signature,
            Some(baseline),
            now,
        )?;
        if now.saturating_sub(u64::from(next.time)) > STREAM_AGE {
            return Err("Delayed deployment head".into());
        }
        if let Some(last) = cursor {
            if next.number <= last.number {
                return Err("Deployment stream did not advance".into());
            }
        } else if before.is_some() {
            return Err("Missing initial signed deployment snapshot".into());
        }
        let changes = match before {
            Some(root) if root == baseline.root => Some(
                psibase::deployments::verify_transition(&root, &next.root, &transition)
                    .ok_or("Incomplete deployment change proof")?,
            ),
            None if transition.is_empty() => None,
            _ => return Err("Deployment stream missed an update".into()),
        };
        // An independently verified account GET may have reached this block
        // first. Do not roll back to a queued frame or extend its deadline.
        if next.number < s.head.number {
            return Ok(next);
        }
        if next.number == s.head.number && s.head != next {
            return Err("Conflicting signed deployment head".into());
        }
        if next.number > s.head.number && cursor.is_some_and(|c| c.number < s.head.number) {
            signed::verify_current(
                &self.pin,
                &r.chain,
                &r.header,
                &r.signature,
                Some(&s.head),
                now,
            )?;
        }
        let old = s.head.root;
        self.persist(&mut s, next)?;
        if old != next.root {
            if let Some(changed) = changes.filter(|_| before == Some(old)) {
                if trace() {
                    eprintln!(
                        "Deployment transition verified block={} changed={} proof={}B active={}",
                        next.number,
                        changed.len(),
                        transition.len(),
                        s.active.len()
                    );
                }
                // Entries came from canonical account leaves, including a
                // proved absence for removals. Unchanged subtrees have the
                // same commitment in both roots, so retain all their claims.
                s.claims.retain(|_, d| {
                    changed
                        .binary_search_by_key(&d.account, |entry| entry.0)
                        .is_err()
                });
                let affected = s.active.iter().find_map(|(name, d)| {
                    let i = changed
                        .binary_search_by_key(&d.account, |entry| entry.0)
                        .ok()?;
                    (changed[i].1 != Some(*d)).then(|| name.clone())
                });
                if let Some(name) = affected {
                    return Err(s.changed(&name));
                }
            } else {
                // Startup, a reconnect across a new root, or a transition
                // over the size budget. Never trust a reset's missing list.
                s.claims.clear();
            }
        }
        if cursor.is_none() || s.claims.len() != s.active.len() {
            if trace() {
                eprintln!(
                    "Deployment snapshot verified block={} cached={} active={}",
                    next.number,
                    s.claims.len(),
                    s.active.len()
                );
            }
            self.reconcile(&mut s, f, &crate::deployments::CORE)?;
        }
        s.monitor = Monitor::Online(Instant::now());
        s.ready()?;
        Ok(next)
    }
    fn connect(&self, f: &Fetch) -> Check<(Subscription, Checkpoint)> {
        let mut feed = f.subscribe()?;
        let checkpoint = self.event(f, &f.update(&mut feed)?, None)?;
        Ok((feed, checkpoint))
    }
    pub fn watch(
        self: &Arc<Self>,
        f: Arc<Fetch>,
        notify: impl Fn(Notice) + Send + 'static,
    ) -> Check<Watch> {
        // Finish the first verified snapshot before creating the WebKit
        // transport. Subsequent heads arrive without a request per file.
        let (mut feed, mut cursor) = self.connect(&f)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let live = self.clone();
        let worker = std::thread::Builder::new()
            .name("signed-deployments".into())
            .spawn(move || {
                let mut delay = 1;
                while !stop.load(Ordering::Acquire) {
                    let result = f
                        .update(&mut feed)
                        .and_then(|raw| live.event(&f, &raw, Some(&cursor)));
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    match result {
                        Ok(head) => {
                            cursor = head;
                            delay = 1;
                            continue;
                        }
                        Err(e) => {
                            if trace() {
                                eprintln!("Deployment feed stopped: {e}")
                            }
                        }
                    }
                    drop(feed);
                    let mut announced = false;
                    loop {
                        if stop.load(Ordering::Acquire) {
                            return;
                        }
                        {
                            let Ok(mut s) = live.state.lock() else { return };
                            if let Monitor::Changed(name) = &s.monitor {
                                notify(Notice::Changed(name.clone()));
                                return;
                            }
                            s.monitor = Monitor::Offline;
                        }
                        if !announced {
                            notify(Notice::Offline);
                            announced = true
                        }
                        std::thread::park_timeout(Duration::from_secs(delay));
                        if stop.load(Ordering::Acquire) {
                            return;
                        }
                        delay = (delay * 2).min(8);
                        match live.connect(&f) {
                            Ok(pair) => {
                                (feed, cursor) = pair;
                                notify(Notice::Online);
                                break;
                            }
                            Err(e) => {
                                if trace() {
                                    eprintln!("Deployment reconnect: {e}")
                                }
                            }
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Watch {
            stop: stopping,
            worker,
        })
    }
    pub fn chain_id(&self) -> &str {
        &self.chain
    }
    pub fn head_stamp(&self) -> Check<(String, String)> {
        let s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        Ok((s.head.number.to_string(), files::hex(&s.head.id)))
    }
    pub fn confirm(&self, f: &Fetch, names: &[&str]) -> Check<()> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        self.authorize(&mut s, f, names)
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
    // The cache holds only untrusted directory evidence. Replay every listing
    // through the normal UnixFS verifier, against the newly proven site CID.
    // One bounded slot per core app. Never cache file responses or grants here.
    fn directory(
        &self,
        f: &Fetch,
        a: &str,
        root: Hash,
    ) -> Check<(crate::verified_site::Directory, HashMap<String, Vec<u8>>)> {
        let fetch = |path: &str| f.evidence("ipfs", path);
        if !crate::deployments::CORE.contains(&a) {
            return verified_folder::load_batched(root, |paths| parallel(paths, fetch));
        }
        const LIMIT: usize = 4 << 20;
        let path = self.store.with_extension(format!("{a}.directory"));
        if let Ok(data) = fs::metadata(&path).and_then(|m| {
            if m.len() <= LIMIT as u64 {
                fs::read(&path)
            } else {
                Ok(Vec::new())
            }
        }) {
            if data.len() <= LIMIT && data.starts_with(&root) {
                let mut remaining = &data[32..];
                if let Ok(result) = verified_folder::load(root, |_| {
                    let n = u32::from_le_bytes(
                        remaining
                            .get(..4)
                            .ok_or("Missing cached record")?
                            .try_into()
                            .unwrap(),
                    ) as usize;
                    let bytes = remaining.get(4..4 + n).ok_or("Truncated cached record")?;
                    remaining = &remaining[4 + n..];
                    Ok(bytes.to_vec())
                }) {
                    if trace() {
                        eprintln!("Deployment verified cached directory {a}");
                    }
                    return Ok(result);
                }
            }
        }
        let mut data = root.to_vec();
        let result = verified_folder::load_batched(root, |urls| {
            let responses = parallel(urls, fetch)?;
            for bytes in &responses {
                if data.len() <= LIMIT {
                    data.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    data.extend_from_slice(bytes);
                }
            }
            Ok(responses)
        })?;
        if data.len() <= LIMIT {
            let tmp = path.with_extension("partial");
            if fs::write(&tmp, data).is_ok() {
                let _ = fs::rename(tmp, path);
            }
        }
        Ok(result)
    }
    fn package(&self, f: &Fetch, a: &str, root: Hash) -> Check<Arc<Package>> {
        let (files, policy) = self.directory(f, a, root)?;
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

        Ok(Arc::new(Package { site, policy }))
    }
    pub fn prepare_core(&self, f: &Fetch) -> Check<()> {
        let core = crate::deployments::CORE;
        let snapshot = {
            let s = self
                .state
                .lock()
                .map_err(|_| "Deployment state unavailable")?;
            s.ready()?;
            core.map(|a| (a, s.active[a].site))
        };
        let start = Instant::now();
        let packages = parallel(&snapshot, |(a, root)| self.package(f, a, root))?;
        let mut names = core.to_vec();
        for p in &packages {
            names.extend(p.site.binaries.keys().map(String::as_str));
        }
        names.sort_unstable();
        names.dedup();
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Deployment state unavailable")?;
        self.authorize(&mut s, f, &names)?;
        for (a, p) in core.into_iter().zip(packages) {
            s.packages.insert(a.into(), p);
        }
        if trace() {
            eprintln!("Deployment parallel core directories {:?}", start.elapsed());
        }
        Ok(())
    }
    pub fn page<'a>(&'a self, f: &Fetch, names: &[&str], owner: Option<&str>) -> Check<Page<'a>> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| "Signed deployment session stopped")?;
        self.authorize(&mut s, f, names)?;
        let mut page = Page {
            owner: self,
            loaded: None,
            codes: BTreeMap::new(),
            release: None,
        };
        if let Some(a) = owner {
            if !s.packages.contains_key(a) {
                let root = s.claims.get(a).ok_or("Missing account proof")?.site;
                // The feed must keep advancing while the first IPFS walk is
                // in flight. Recheck under the current root before admission.
                drop(s);
                let package = self.package(f, a, root)?;
                s = self
                    .state
                    .lock()
                    .map_err(|_| "Signed deployment session stopped")?;
                self.authorize(&mut s, f, names)?;
                if s.claims.get(a).map(|d| d.site) != Some(root) {
                    return Err("Package changed while loading".into());
                }
                s.packages.entry(a.to_owned()).or_insert(package);
            }
            let p = s.packages[a].clone();
            let mut entries = names.to_vec();
            entries.extend(p.site.binaries.keys().map(String::as_str));
            if !p.site.binaries.is_empty() {
                self.authorize(&mut s, f, &entries)?
            }
            for key in p.site.binaries.keys() {
                page.codes.insert(key.clone(), s.claims[key].code);
            }
            // Bind the same claims used to serve this response, including
            // numbered services and changes that leave the site unchanged.
            let modules = p
                .site
                .binaries
                .keys()
                .map(String::as_str)
                .chain([a])
                .map(|name| (name.to_string(), files::hex(&s.claims[name].leaf())))
                .collect();
            let manifest = p
                .site
                .files
                .get("/psibase.json")
                .and_then(|(id, _)| p.policy.get(id));
            page.release = Some(crate::app_pins::Release::new(
                a,
                &p.site,
                &modules,
                self.linkage.get(a),
                manifest.map(Vec::as_slice),
            )?);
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
    #[test]
    fn signed_transition_reuses_unchanged_claims_and_blocks_a_live_change() {
        use crate::signed_deployments::tests::Chain;
        use psibase::{
            deployments::{branch, TransitionWriter},
            psio::to_pssz,
            BlockHeader, BlockTime,
        };
        let c = Chain::new();
        let mut initial = c.head();
        let t = now().unwrap() as u32 - 5;
        initial.time = BlockTime::from_ticks(t);
        let home = Deployment {
            account: account("home").unwrap().value,
            site: [1; 32],
            ..Default::default()
        };
        let other = Deployment {
            account: account("github").unwrap().value,
            site: [2; 32],
            ..Default::default()
        };
        let bit = 63 - (home.account ^ other.account).leading_zeros() as u8;
        let digest = |a: Deployment, b: Deployment| {
            if a.account < b.account {
                branch(bit, &a.leaf(), &b.leaf())
            } else {
                branch(bit, &b.leaf(), &a.leaf())
            }
        };
        initial.deploymentRoot = Some(digest(home, other));
        let envelope = |h: &BlockHeader| Envelope {
            header: to_pssz(h),
            signature: c.sign(h),
            chain: c.pin.chain,
            proof: None,
        };
        let first = envelope(&initial);
        let dir = std::env::temp_dir().join(format!("deployment-monitor-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let host = "signed.localhost";
        let profile = serde_json::json!({
            "format":2,"authority":host,"chain":files::hex(&first.chain),
            "consensus":files::hex(&to_pssz(&c.consensus)),
            "header":files::hex(&first.header),"signature":files::hex(&first.signature)
        });
        let live = Live::open(host, &dir, &serde_json::to_vec(&profile).unwrap()).unwrap();
        let f = Fetch::new(host, &live.root, "signed:").unwrap();
        let base = {
            let mut s = live.state.lock().unwrap();
            s.active.insert("home".into(), home);
            s.claims = s.active.clone();
            s.head
        };
        let successor = |old: &Checkpoint, root: Hash| {
            let mut h = initial.clone();
            h.blockNum = old.number + 1;
            h.commitNum = h.blockNum;
            h.time = BlockTime::from_ticks(old.time + 1);
            h.previous = old.id;
            h.deploymentRoot = Some(root);
            Update {
                head: envelope(&h),
                before: Some(old.root),
                transition: Vec::new(),
            }
        };
        let change = |from: Deployment, to: Deployment, fixed: Deployment| {
            let mut w = TransitionWriter::default();
            w.fork(bit).unwrap();
            if from.account > fixed.account {
                w.shared(&fixed.leaf()).unwrap()
            }
            w.change(Some(from), Some(to)).unwrap();
            if from.account < fixed.account {
                w.shared(&fixed.leaf()).unwrap()
            }
            w.into_bytes()
        };
        let other2 = Deployment {
            site: [3; 32],
            ..other
        };
        let mut u = successor(&base, digest(home, other2));
        // A signed new root alone cannot carry the old claims forward.
        assert!(live.event(&f, &to_pssz(&u), Some(&base)).is_err());
        u.transition = change(other, other2, home);
        let mut bad = u.clone();
        bad.transition[4] ^= 1;
        assert!(live.event(&f, &to_pssz(&bad), Some(&base)).is_err());
        bad = u.clone();
        bad.head.signature[0] ^= 1;
        assert!(live.event(&f, &to_pssz(&bad), Some(&base)).is_err());
        assert_eq!(live.state.lock().unwrap().head, base);
        let next = live.event(&f, &to_pssz(&u), Some(&base)).unwrap();
        assert_eq!(live.state.lock().unwrap().claims.get("home"), Some(&home));
        // There is no server here. Reusing this proven claim needs no I/O.
        live.confirm(&f, &["home"]).unwrap();
        assert!(live.event(&f, &to_pssz(&u), Some(&next)).is_err());
        let quiet = successor(&next, next.root);
        assert!(live.event(&f, &to_pssz(&quiet), Some(&base)).is_err());
        let current = live.event(&f, &to_pssz(&quiet), Some(&next)).unwrap();
        live.state.lock().unwrap().monitor = Monitor::Offline;
        assert!(live.confirm(&f, &["home"]).is_err());
        let home2 = Deployment {
            code: [7; 32],
            ..home
        };
        let mut update = successor(&current, digest(home2, other2));
        update.transition = change(home, home2, other2);
        assert!(live
            .event(&f, &to_pssz(&update), Some(&current))
            .unwrap_err()
            .contains("home changed"));
        assert!(live.confirm(&f, &["home"]).is_err());
        assert!(
            matches!(&live.state.lock().unwrap().monitor,Monitor::Changed(name) if name=="home")
        );
        drop(live);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "requires a signed chain publishing on the deployment WebSocket"]
    fn signed_chain_subscription() {
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let dir = std::env::temp_dir().join(format!("pside-monitor-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let profile = crate::deployments::Catalog::read(&authority).unwrap();
        let live = Live::open(&authority, &dir, &profile).unwrap();
        let f = Fetch::new(&authority, &live.root, "signed:").unwrap();
        let (mut feed, first) = live.connect(&f).unwrap();
        assert_eq!(live.state.lock().unwrap().active.len(), CORE.len());
        let next = live
            .event(&f, &f.update(&mut feed).unwrap(), Some(&first))
            .unwrap();
        assert!(next.number > first.number);
        live.confirm(&f, &CORE).unwrap();
        drop(live);
        fs::remove_dir_all(dir).unwrap();
    }
}
